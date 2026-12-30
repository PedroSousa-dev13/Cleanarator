// Docker na vertente developer (mínimo, FR-08): detetar imagens "dangling"
// e volumes não utilizados, e medir o espaço das imagens. A CLI é invocada
// por `std::process::Command` — sem crates novas.
//
// Segurança: volumes NUNCA são apagados automaticamente (apagar um volume
// pode perder dados) — voltam como não apagáveis, motivo "confirmação
// manual". Imagens dangling só são removidas via `docker rmi` quando
// selecionadas e confirmadas no diálogo; o resto é deteção + medição.

use crate::core::delete::{
    DeleteItemResult, DeleteMode, DeleteReason, DeleteStatus, make_result,
};
use crate::core::developer::{CacheImpact, DevArtifact, DevArtifactType, DevNotRemovableReason, DevRemoval};
use serde::Serialize;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DockerUnavailableReason {
    /// A CLI não arranhou (Docker não instalado ou fora do PATH).
    NotInstalled,
    /// A CLI correu mas o daemon não respondeu.
    DaemonUnavailable,
    /// Um comando de listagem falhou (detalhe com o erro da CLI).
    CommandFailed,
    /// A CLI não respondeu a tempo.
    Timeout,
}

/// Espaço ocupado e recuperável de um bloco do `docker system df` (WP4).
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerUsage {
    pub size_bytes: u64,
    pub reclaimable_bytes: u64,
}

/// Resumo dos quatro blocos do Docker: imagens, contentores, volumes locais
/// e build cache.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerSummary {
    pub images: DockerUsage,
    pub containers: DockerUsage,
    pub local_volumes: DockerUsage,
    pub build_cache: DockerUsage,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DockerReport {
    pub available: bool,
    pub reason: Option<DockerUnavailableReason>,
    /// Detalhe do erro da CLI (stderr), quando existir.
    pub detail: Option<String>,
    /// Resumo `Size`/`Reclaimable` dos quatro blocos (WP4).
    pub summary: Option<DockerSummary>,
    /// Imagens dangling (deteção + medição; remoção só por seleção+confirmação).
    pub dangling_images: Vec<DevArtifact>,
    /// Entradas do build cache (`buildx du`), removíveis só por id confirmado.
    pub build_cache: Vec<DevArtifact>,
    /// Volumes não utilizados por contêineres — nunca apagados automaticamente.
    pub unused_volumes: Vec<DevArtifact>,
}

/// Resultado de uma invocação da CLI Docker. `spawn_failed` separa "não
/// instalado" de "daemon sem resposta"; `timed_out` cobre o espera excedida.
#[derive(Clone, Debug, Default)]
pub struct DockerRun {
    pub ok: bool,
    pub spawn_failed: bool,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Como a CLI é invocada — injetável para que os testes nunca toquem no
/// Docker real.
pub type DockerRunner<'a> = &'a mut dyn FnMut(&[&str]) -> DockerRun;

/// Espera máxima por comando da CLI (15 s). Um daemon agonizante não pode
/// segurar a análise para sempre.
const CLI_TIMEOUT: Duration = Duration::from_secs(15);

/// Poll do processo: barato e suficiente para comandos de listagem.
const POLL: Duration = Duration::from_millis(100);

/// Cria um `DockerRun` de falha (para testes e caminhos de erro).
pub fn failed_run(spawn_failed: bool, timed_out: bool, stderr: &str) -> DockerRun {
    DockerRun {
        ok: false,
        spawn_failed,
        timed_out,
        stdout: String::new(),
        stderr: stderr.to_string(),
    }
}

/// Deteta imagens dangling e volumes não utilizados. Nunca falha globalmente:
/// Docker indisponível é reportado como categoria indisponível com motivo,
/// e a operação inteira continua.
pub fn collect_docker(run: DockerRunner) -> DockerReport {
    let version = run(&["version", "--format", "{{.Server.Version}}"]);
    if !version.ok {
        let reason = if version.timed_out {
            DockerUnavailableReason::Timeout
        } else if version.spawn_failed {
            DockerUnavailableReason::NotInstalled
        } else {
            DockerUnavailableReason::DaemonUnavailable
        };
        return unavailable(reason, &version.stderr);
    }

    // WP4: resumo Size/Reclaimable dos 4 blocos (best-effort: uma versão
    // antiga do Docker que não suporte `--format` não invalida a análise).
    let df = run(&[
        "system",
        "df",
        "--format",
        "{{.Type}}\t{{.Size}}\t{{.Reclaimable}}",
    ]);
    let summary = if df.ok {
        parse_system_df(&df.stdout)
    } else {
        None
    };
    // `system df -v` dá o tamanho real por volume local (antes reportado como 0).
    let df_verbose = run(&["system", "df", "-v"]);
    let volume_sizes = if df_verbose.ok {
        parse_volume_sizes(&df_verbose.stdout)
    } else {
        std::collections::HashMap::new()
    };

    let images = run(&[
        "image",
        "ls",
        "--filter",
        "dangling=true",
        "--format",
        "{{.ID}}\t{{.Size}}",
    ]);
    if !images.ok {
        return command_failed(&images);
    }
    let volumes = run(&["volume", "ls", "--filter", "dangling=true", "--format", "{{.Name}}"]);
    if !volumes.ok {
        return command_failed(&volumes);
    }
    // Build cache: `buildx du`, com fallback para `builder du`.
    let mut build = run(&["buildx", "du", "--format", "{{.ID}}\t{{.Size}}"]);
    if !build.ok {
        build = run(&["builder", "du", "--format", "{{.ID}}\t{{.Size}}"]);
    }

    DockerReport {
        available: true,
        reason: None,
        detail: None,
        summary,
        dangling_images: images
            .stdout
            .lines()
            .filter_map(parse_image_line)
            .collect(),
        build_cache: if build.ok {
            build.stdout.lines().filter_map(parse_build_cache_line).collect()
        } else {
            Vec::new()
        },
        unused_volumes: volumes
            .stdout
            .lines()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| unused_volume(name, volume_sizes.get(name).copied().unwrap_or(0)))
            .collect(),
    }
}

/// Volume não utilizado: nunca apagável pela app — apagar um volume pode
/// perder dados, exige confirmação manual do utilizador.
fn unused_volume(name: &str, size_bytes: u64) -> DevArtifact {
    DevArtifact {
        artifact_type: DevArtifactType::DockerVolume,
        path: name.to_string(),
        size_bytes,
        protected: false,
        removal: DevRemoval::NotRemovable {
            reason: DevNotRemovableReason::ManualConfirmation,
        },
        impact: CacheImpact::ManualOnly,
        requires_close: false,
        last_modified_ms: None,
        requires_admin: false,
    }
}

/// Interpreta `docker system df --format "{{.Type}}\t{{.Size}}\t{{.Reclaimable}}"`.
pub fn parse_system_df(stdout: &str) -> Option<DockerSummary> {
    let mut summary = DockerSummary::default();
    let mut rows = 0;
    for line in stdout.lines() {
        let mut cols = line.split('\t');
        let (Some(kind), Some(size), Some(reclaimable)) = (cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        let usage = DockerUsage {
            size_bytes: parse_docker_size(size.trim()),
            reclaimable_bytes: parse_docker_size(reclaimable.trim()),
        };
        match kind.trim().to_ascii_lowercase().as_str() {
            "images" => summary.images = usage,
            "containers" => summary.containers = usage,
            "local volumes" => summary.local_volumes = usage,
            "build cache" => summary.build_cache = usage,
            _ => continue,
        }
        rows += 1;
    }
    (rows > 0).then_some(summary)
}

/// Interpreta a secção «Local Volumes space usage:» de `docker system df -v`.
pub fn parse_volume_sizes(stdout: &str) -> std::collections::HashMap<String, u64> {
    let mut map = std::collections::HashMap::new();
    let mut in_section = false;
    let mut header_seen = false;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Local Volumes space usage") {
            in_section = true;
            header_seen = false;
            continue;
        }
        if !in_section {
            continue;
        }
        if trimmed.is_empty() {
            if header_seen {
                break;
            }
            continue;
        }
        if !header_seen {
            header_seen = true;
            continue;
        }
        let mut cols = trimmed.split_whitespace();
        let Some(name) = cols.next() else { continue };
        if name.eq_ignore_ascii_case("<none>") {
            continue;
        }
        // Formato: VOLUME NAME  LINKS  SIZE (a última coluna é o tamanho).
        if let Some(size) = cols.last() {
            map.insert(name.to_string(), parse_docker_size(size));
        }
    }
    map
}

fn parse_build_cache_line(line: &str) -> Option<DevArtifact> {
    let (id, size) = line.split_once('\t')?;
    let id = id.trim();
    if id.is_empty() || id.starts_with('-') {
        return None;
    }
    Some(DevArtifact {
        artifact_type: DevArtifactType::DockerBuildCache,
        path: id.to_string(),
        size_bytes: parse_docker_size(size.trim()),
        protected: false,
        removal: DevRemoval::DockerBuildCache,
        impact: CacheImpact::Safe,
        requires_close: false,
        last_modified_ms: None,
        requires_admin: false,
    })
}

fn unavailable(reason: DockerUnavailableReason, detail: &str) -> DockerReport {
    DockerReport {
        available: false,
        reason: Some(reason),
        detail: non_empty(detail),
        summary: None,
        dangling_images: Vec::new(),
        build_cache: Vec::new(),
        unused_volumes: Vec::new(),
    }
}

fn command_failed(run: &DockerRun) -> DockerReport {
    unavailable(DockerUnavailableReason::CommandFailed, &run.stderr)
}

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Uma linha de `docker image ls --format "{{.ID}}\t{{.Size}}"`.
fn parse_image_line(line: &str) -> Option<DevArtifact> {
    let (id, size) = line.split_once('\t')?;
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    Some(DevArtifact {
        artifact_type: DevArtifactType::DockerImage,
        path: id.to_string(),
        size_bytes: parse_docker_size(size.trim()),
        protected: false,
        removal: DevRemoval::DockerImage,
        impact: CacheImpact::Safe,
        requires_close: false,
        last_modified_ms: None,
        requires_admin: false,
    })
}

/// Tamanho legível do Docker ("0B", "10MB", "1.5GB", "512kB") em bytes.
/// Texto não reconhecido vale 0 — a medição nunca falha a deteção.
pub fn parse_docker_size(text: &str) -> u64 {
    let (number, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len()));
    let value: f64 = number.trim().parse().unwrap_or(0.0);
    let multiplier: f64 = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "kb" => 1024.0,
        "mb" => 1024.0f64.powi(2),
        "gb" => 1024.0f64.powi(3),
        "tb" => 1024.0f64.powi(4),
        _ => return 0,
    };
    (value * multiplier) as u64
}

/// Apaga imagens Docker APENAS pelos ids da lista confirmada (FR-10), via
/// `docker rmi`. Volumes nunca passam por aqui. Cada id devolve sempre um
/// resultado com motivo.
pub fn delete_docker_images(
    run: DockerRunner,
    ids: &[String],
    mode: DeleteMode,
) -> Vec<DeleteItemResult> {
    ids.iter()
        .map(|id| {
            let trimmed = id.trim();
            if trimmed.is_empty() || trimmed.starts_with('-') {
                return make_result(id, DeleteStatus::Protected, 0, 0, None, None);
            }
            if mode == DeleteMode::Simulate {
                // Simulação: valida formato, nunca invoca `docker rmi`.
                return make_result(id, DeleteStatus::Simulated, 0, 0, None, None);
            }
            let outcome = run(&["rmi", trimmed]);
            if outcome.ok {
                // Docker images são sempre removidas permanentemente via CLI.
                make_result(
                    id,
                    DeleteStatus::Deleted,
                    0,
                    0,
                    Some(DeleteReason::DockerPermanent),
                    None,
                )
            } else {
                make_result(
                    id,
                    DeleteStatus::Failed,
                    0,
                    0,
                    None,
                    non_empty(&outcome.stderr),
                )
            }
        })
        .collect()
}

/// WP4: apaga APENAS entradas confirmadas do build cache, por id, via
/// `docker buildx prune --filter id=<id> -f`. Nunca invoca
/// `docker system prune -a` nem `docker volume rm`. Em `Simulate` não escreve.
pub fn delete_docker_build_cache(
    run: DockerRunner,
    ids: &[String],
    mode: DeleteMode,
) -> Vec<DeleteItemResult> {
    ids.iter()
        .map(|id| {
            let trimmed = id.trim();
            if trimmed.is_empty() || trimmed.starts_with('-') {
                return make_result(id, DeleteStatus::Protected, 0, 0, None, None);
            }
            if mode == DeleteMode::Simulate {
                return make_result(id, DeleteStatus::Simulated, 0, 0, None, None);
            }
            let outcome = run(&["buildx", "prune", "--filter", &format!("id={trimmed}"), "-f"]);
            if outcome.ok {
                make_result(
                    id,
                    DeleteStatus::Deleted,
                    0,
                    0,
                    Some(DeleteReason::DockerPermanent),
                    None,
                )
            } else {
                make_result(id, DeleteStatus::Failed, 0, 0, None, non_empty(&outcome.stderr))
            }
        })
        .collect()
}

/// Runner real: `docker <args>` sem janela de consola, com timeout.
pub fn run_docker_cli(args: &[&str]) -> DockerRun {
    let mut command = Command::new("docker");
    command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => return failed_run(true, false, ""),
    };

    let deadline = Instant::now() + CLI_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return failed_run(false, true, "");
                }
                thread::sleep(POLL);
            }
            Err(_) => return failed_run(true, false, ""),
        }
    }

    match child.wait_with_output() {
        Ok(output) => DockerRun {
            ok: output.status.success(),
            spawn_failed: false,
            timed_out: false,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        },
        Err(_) => failed_run(false, false, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_run(stdout: &str) -> DockerRun {
        DockerRun {
            ok: true,
            spawn_failed: false,
            timed_out: false,
            stdout: stdout.to_string(),
            stderr: String::new(),
        }
    }

    /// CLI Docker falsa: responde por comando gravado. Os testes nunca
    /// tocam no Docker real.
    #[derive(Default)]
    struct FakeDocker {
        calls: Vec<String>,
        version: DockerRun,
        images_stdout: String,
        volumes_stdout: String,
        df_summary_stdout: String,
        df_verbose_stdout: String,
        buildx_stdout: String,
        rmi_fail: Vec<String>,
    }

    impl FakeDocker {
        fn handle(&mut self, args: &[&str]) -> DockerRun {
            self.calls.push(args.join(" "));
            match args.first().copied().unwrap_or("") {
                "version" => self.version.clone(),
                "system" => match args.get(1).copied().unwrap_or("") {
                    "df" if args.contains(&"-v") => ok_run(&self.df_verbose_stdout),
                    "df" => ok_run(&self.df_summary_stdout),
                    _ => failed_run(false, false, "unexpected system command"),
                },
                "image" => ok_run(&self.images_stdout),
                "volume" => ok_run(&self.volumes_stdout),
                "buildx" | "builder" => match args.get(1).copied().unwrap_or("") {
                    "du" => ok_run(&self.buildx_stdout),
                    "prune" => ok_run(""),
                    _ => failed_run(false, false, "unexpected buildx command"),
                },
                "rmi" => {
                    let id = args.get(1).copied().unwrap_or("");
                    if self.rmi_fail.iter().any(|failed| failed == id) {
                        failed_run(false, false, "no such image")
                    } else {
                        ok_run("")
                    }
                }
                _ => failed_run(false, false, "unexpected command"),
            }
        }
    }

    fn working_fake() -> FakeDocker {
        FakeDocker {
            calls: Vec::new(),
            version: ok_run("27.3.1"),
            images_stdout: "aaa111\t10MB\nbbb222\t1.5GB".to_string(),
            volumes_stdout: "vol-a\nvol-b".to_string(),
            df_summary_stdout: "Images\t2GB\t500MB\nContainers\t100MB\t20MB\nLocal Volumes\t3GB\t1GB\nBuild Cache\t900MB\t400MB\n".to_string(),
            df_verbose_stdout: "Local Volumes space usage:\n\nVOLUME NAME   LINKS   SIZE\nvol-a   0   2GB\nvol-b   1   1GB\n\nBuild cache usage: 900MB\n".to_string(),
            buildx_stdout: "bc-1\t12MB\nbc-2\t1GB".to_string(),
            rmi_fail: Vec::new(),
        }
    }

    #[test]
    fn detects_dangling_images_and_unused_volumes_with_sizes() {
        let mut fake = working_fake();
        let report = collect_docker(&mut |args| fake.handle(args));

        assert!(report.available);
        assert_eq!(report.reason, None);

        assert_eq!(report.dangling_images.len(), 2);
        assert_eq!(report.dangling_images[0].path, "aaa111");
        assert_eq!(report.dangling_images[0].size_bytes, 10 * 1024 * 1024);
        assert_eq!(report.dangling_images[1].path, "bbb222");
        assert_eq!(
            report.dangling_images[1].size_bytes,
            (1.5 * 1024.0f64.powi(3)) as u64
        );
        // Imagem apagável apenas via docker rmi (seleção + confirmação).
        assert!(report
            .dangling_images
            .iter()
            .all(|image| image.removal == DevRemoval::DockerImage));

        let summary = report.summary.expect("resumo system df");
        assert_eq!(summary.images.size_bytes, 2 * 1024u64.pow(3));
        assert_eq!(summary.images.reclaimable_bytes, 500 * 1024u64.pow(2));
        assert_eq!(summary.local_volumes.reclaimable_bytes, 1024u64.pow(3));
        assert_eq!(summary.build_cache.reclaimable_bytes, 400 * 1024u64.pow(2));

        assert_eq!(report.build_cache.len(), 2);
        assert_eq!(report.build_cache[0].path, "bc-1");
        assert_eq!(report.build_cache[0].size_bytes, 12 * 1024u64.pow(2));
        assert!(report.build_cache.iter().all(|c| c.removal == DevRemoval::DockerBuildCache));

        assert_eq!(report.unused_volumes.len(), 2);
        assert_eq!(report.unused_volumes[0].size_bytes, 2 * 1024u64.pow(3));
        assert_eq!(report.unused_volumes[1].size_bytes, 1024u64.pow(3));
        // Volumes nunca apagados automaticamente.
        assert!(report.unused_volumes.iter().all(|volume| volume.removal
            == DevRemoval::NotRemovable {
                reason: DevNotRemovableReason::ManualConfirmation
            }));

        // Apenas comandos de leitura; nada é apagado pela deteção.
        assert_eq!(
            fake.calls,
            vec![
                "version --format {{.Server.Version}}",
                "system df --format {{.Type}}\t{{.Size}}\t{{.Reclaimable}}",
                "system df -v",
                "image ls --filter dangling=true --format {{.ID}}\t{{.Size}}",
                "volume ls --filter dangling=true --format {{.Name}}",
                "buildx du --format {{.ID}}\t{{.Size}}",
            ]
        );
    }

    #[test]
    fn missing_docker_is_reported_with_reason_not_global_failure() {
        // Docker não instalado: a CLI não arranca.
        let mut not_installed = FakeDocker {
            version: failed_run(true, false, ""),
            ..Default::default()
        };
        let report = collect_docker(&mut |args| not_installed.handle(args));
        assert!(!report.available);
        assert_eq!(report.reason, Some(DockerUnavailableReason::NotInstalled));
        assert!(report.dangling_images.is_empty() && report.unused_volumes.is_empty());
        // Não tenta mais comandos depois do falhanço.
        assert_eq!(not_installed.calls.len(), 1);

        // Daemon sem resposta: motivo próprio, com detalhe do stderr.
        let mut daemon_down = FakeDocker {
            version: failed_run(false, false, "Cannot connect to the Docker daemon"),
            ..Default::default()
        };
        let report = collect_docker(&mut |args| daemon_down.handle(args));
        assert!(!report.available);
        assert_eq!(
            report.reason,
            Some(DockerUnavailableReason::DaemonUnavailable)
        );
        assert_eq!(
            report.detail.as_deref(),
            Some("Cannot connect to the Docker daemon")
        );
    }

    #[test]
    fn listing_failure_reports_reason_and_deletes_nothing() {
        // Runner que falha só na listagem de imagens: a categoria volta como
        // indisponível com motivo; nada é apagado.
        let mut calls = Vec::new();
        let report = collect_docker(&mut |args: &[&str]| -> DockerRun {
            calls.push(args.join(" "));
            match args.first().copied().unwrap_or("") {
                "version" => ok_run("27.3.1"),
                "image" => failed_run(false, false, "permission denied on the docker socket"),
                _ => ok_run(""),
            }
        });
        assert!(!report.available);
        assert_eq!(report.reason, Some(DockerUnavailableReason::CommandFailed));
        assert_eq!(
            report.detail.as_deref(),
            Some("permission denied on the docker socket")
        );
        assert!(report.unused_volumes.is_empty());
        assert_eq!(
            calls,
            vec![
                "version --format {{.Server.Version}}",
                "system df --format {{.Type}}\t{{.Size}}\t{{.Reclaimable}}",
                "system df -v",
                "image ls --filter dangling=true --format {{.ID}}\t{{.Size}}",
            ]
        );
    }

    #[test]
    fn parse_docker_size_handles_common_units() {
        assert_eq!(parse_docker_size("0B"), 0);
        assert_eq!(parse_docker_size("512B"), 512);
        assert_eq!(parse_docker_size("512kB"), 512 * 1024);
        assert_eq!(parse_docker_size("10MB"), 10 * 1024 * 1024);
        assert_eq!(parse_docker_size("1.5GB"), (1.5 * 1024.0f64.powi(3)) as u64);
        assert_eq!(parse_docker_size("2TB"), 2 * 1024u64.pow(4));
        // Texto não reconhecido: 0, nunca pânico.
        assert_eq!(parse_docker_size("unknown"), 0);
        assert_eq!(parse_docker_size(""), 0);
    }

    #[test]
    fn deletes_only_confirmed_image_ids() {
        let mut fake = FakeDocker {
            rmi_fail: vec!["bbb".to_string()],
            ..working_fake()
        };
        let ids = vec!["aaa".to_string(), "bbb".to_string()];
        let results = delete_docker_images(&mut |args| fake.handle(args), &ids, DeleteMode::Permanent);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].path, "aaa");
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].reason, Some(DeleteReason::DockerPermanent));
        assert_eq!(results[1].path, "bbb");
        assert_eq!(results[1].status, DeleteStatus::Failed);
        // Motivo do falhanço disponível para o relatório.
        assert_eq!(results[1].detail.as_deref(), Some("no such image"));

        // Apenas os ids confirmados; nenhum outro comando (nem volumes).
        assert_eq!(fake.calls, vec!["rmi aaa", "rmi bbb"]);
    }

    #[test]
    fn simulate_never_calls_docker_rmi() {
        let mut fake = working_fake();
        let ids = vec!["aaa".to_string(), "bbb".to_string(), "-rm".to_string()];
        let results = delete_docker_images(
            &mut |args| fake.handle(args),
            &ids,
            DeleteMode::Simulate,
        );
        assert_eq!(results[0].status, DeleteStatus::Simulated);
        assert_eq!(results[1].status, DeleteStatus::Simulated);
        assert_eq!(results[2].status, DeleteStatus::Protected);
        assert!(fake.calls.is_empty(), "Simulate não chama a CLI Docker: {:?}", fake.calls);
    }

    #[test]
    fn build_cache_deletion_only_prunes_confirmed_ids_and_never_prunes_all() {
        let mut fake = working_fake();
        let ids = vec!["bc-1".to_string(), "-a".to_string()];
        let results = delete_docker_build_cache(&mut |args| fake.handle(args), &ids, DeleteMode::Permanent);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[1].status, DeleteStatus::Protected);
        assert_eq!(fake.calls, vec!["buildx prune --filter id=bc-1 -f"]);

        let mut fake2 = working_fake();
        let results = delete_docker_build_cache(&mut |args| fake2.handle(args), &ids, DeleteMode::Simulate);
        assert_eq!(results[0].status, DeleteStatus::Simulated);
        assert_eq!(results[1].status, DeleteStatus::Protected);
        assert!(fake2.calls.is_empty(), "Simulate não chama a CLI Docker");
    }

    #[test]
    fn parses_system_df_and_verbose_volume_sizes() {
        assert!(parse_system_df("unsupported").is_none());
        let summary = parse_system_df(
            "Images\t2GB\t500MB\nContainers\t100MB\t20MB\nLocal Volumes\t3GB\t1GB\nBuild Cache\t900MB\t400MB\n",
        )
        .unwrap();
        assert_eq!(summary.containers.size_bytes, 100 * 1024 * 1024);
        assert_eq!(summary.local_volumes.reclaimable_bytes, 1024 * 1024 * 1024);
        let sizes = parse_volume_sizes(
            "Images space usage:\n\nREPOSITORY   SIZE\n\nLocal Volumes space usage:\n\nVOLUME NAME   LINKS   SIZE\nvol-a   0   2GB\n<none>   1   1GB\nvol-b   2   512kB\n\nBuild cache usage: 900MB\n",
        );
        assert_eq!(sizes.get("vol-a"), Some(&(2 * 1024u64.pow(3))));
        assert_eq!(sizes.get("vol-b"), Some(&(512 * 1024)));
        assert!(!sizes.contains_key("<none>"));
    }
}