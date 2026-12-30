"""Publica apenas os artefactos da compilação Windows da tag protegida."""
import hashlib
import json
import os
import re
from pathlib import Path
from urllib.request import Request, urlopen


def main():
    # LOCAL_RELEASE=true permite publicar os instaladores gerados localmente
    # (GITLAB_TOKEN = PAT com scope `api`); na CI o fluxo é exatamente o anterior.
    local = os.environ.get('LOCAL_RELEASE') == 'true'
    version = json.loads(Path('package.json').read_text())['version']
    tag = f'v{version}' if local else os.environ['CI_COMMIT_TAG']
    if local:
        if not re.fullmatch(r'v\d+\.\d+\.\d+-beta\.\d+', tag):
            raise ValueError('Versão local inválida.')
        project = (f"{os.environ.get('GITLAB_URL', 'https://gitlab.com/api/v4')}"
                   f"/projects/{os.environ.get('CI_PROJECT_ID', '90440262')}")
        headers = {'PRIVATE-TOKEN': os.environ['GITLAB_TOKEN']}
    else:
        if (os.environ['CI_COMMIT_REF_PROTECTED'] != 'true' or tag != f'v{version}'
                or not re.fullmatch(r'v\d+\.\d+\.\d+-beta\.\d+', tag)):
            raise ValueError('A publicação requer uma tag beta protegida.')
        project = f"{os.environ['CI_API_V4_URL']}/projects/{os.environ['CI_PROJECT_ID']}"
        headers = {'JOB-TOKEN': os.environ['CI_JOB_TOKEN']}
    folder = Path('installers')
    sums = folder / 'SHA256SUMS.txt'
    files = [folder / f'Cleanarator_{version}_x64-setup.exe',
             folder / f'Cleanarator_{version}_x64_pt-PT.msi']
    expected = [f'{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}' for f in files]
    if sums.read_text().splitlines() != expected:
        raise ValueError('Integridade dos instaladores não confirmada.')

    links = []
    for file in [*files, sums]:
        url = f'{project}/packages/generic/cleanarator/{version}/{file.name}'
        req = Request(url, data=file.read_bytes(), method='PUT', headers=headers)
        with urlopen(req, timeout=120) as response:
            if response.status != 201:
                raise RuntimeError(f'Falha ao publicar {file.name}')
        links.append({'name': file.name, 'url': url, 'link_type': 'package'})
    description = (
        'Beta do Cleanarator para Windows x64, compilada pela CI a partir de uma tag protegida.\n\n'
        'Instala apenas um dos formatos: NSIS (`.exe`) ou MSI (`.msi`). Verifica o `SHA256SUMS.txt` anexo.\n\n'
        'Os instaladores não estão assinados digitalmente; o Windows SmartScreen pode avisar. '
        'Para suporte, anexa o diagnóstico exportado em Definições → Privacidade.\n\n'
        'Destaques desta beta:\n'
        '- Desinstalação com identidade, raízes extra, fotografia/comparação, limpeza forçada, instalação rastreada, lote e ícones.\n'
        '- Modos de remoção: Reciclagem (predefinição), Simular (não escreve nada) e Permanente (confirmação extra), com elevação UAC por lote.\n'
        '- Exclusões persistentes aplicadas no Rust e diagnóstico exportável em ZIP.\n'
        '- Developer: compactação segura de discos virtuais WSL2/Docker Desktop (nunca os apaga) e tabela de caches extra com impacto e idade.\n'
        '- Análise de disco mais rápida (paralela com cache incremental e backend MFT NTFS quando disponível), tipos de ficheiro, comparação de varrimentos e limpeza selecionada diretamente no mapa de disco.\n'
        '- Limpeza por aplicação: pastas de cache conhecidas com risco/idade, aviso de executáveis em execução (só listagem) e remoção pelo diálogo confirmado.\n'
        '- Limpeza agendada opcional no Programador de Tarefas do Windows (sem elevação, categorias seguras e relatório JSON).\n'
        '- Ponto de restauro opcional antes de operações grandes e desinstalações em lote (num único UAC, com estado tipado quando a Proteção do Sistema está desativada).\n'
        '- Remoção acelerada em lotes grandes: Reciclagem por lotes com um único `IFileOperation` e remoção Permanente em paralelo, mantendo todas as validações de segurança no Rust.\n'
        '- A análise de disco continua em segundo plano quando mudas de página — só o botão Cancelar (ou uma nova análise) interrompe o varrimento.\n'
        '- Correções de fiabilidade: cancelamento isolado por token (um «Cancelar» atrasado nunca aborta uma análise nova), erro tipado de cancelamento e correspondência exata de resultados mesmo com caminhos repetidos.\n'
        '- Abrir pastas depois de uma análise de disco reutiliza a cache da raiz analisada (validação de 1 nível) sem voltar a percorrer a subárvore; drill-downs servidos pela cache não criam resumos novos em Comparar scans.\n'
        '- Limpeza do sistema e caches/raízes do Developer medidas em paralelo com ordem preservada e número limitado de threads.\n'
        '- Developer (WP3): mais caches predefinidas para um fluxo comum (bun, deno, uv, Poetry, VS Code CachedData/Cache, vcpkg, Conan, CMake, node-gyp, Docker buildx e Android build-cache) e painel de sugestões opcionais de raízes de projetos — nada é pré-selecionado.\n'
        '- Docker (WP4): resumo em quatro blocos (Images, Containers, Local Volumes, Build Cache) com tamanho/recuperável via `docker system df -v` e limpeza de build cache confirmada por ID via `docker buildx du`; volumes continuam sem remoção automática e nunca se corre `docker system prune -a`.\n'
        '- WSL (WP4): descoberta de distros via `HKCU\\...\\Lxss` + `wsl -l -v`, `fstrim -a` antes da compactação e opção `--set-sparse true` quando suportada; aviso explícito de que `wsl --shutdown` para todas as distros, e o `.vhdx` nunca é apagado.\n\n'
        'Beta para testes — recomenda-se usar primeiro numa máquina virtual ou com dados de teste.'
    )
    payload = {'tag_name': tag, 'name': f'Cleanarator {tag} · Windows x64',
               'description': description,
               'assets': {'links': links}}
    req = Request(f'{project}/releases', data=json.dumps(payload).encode(),
                  headers={**headers, 'Content-Type': 'application/json'})
    with urlopen(req, timeout=30) as response:
        print(json.load(response)['_links']['self'])


if __name__ == '__main__':
    main()
