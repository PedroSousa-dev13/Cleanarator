import type {
  DeleteStatus,
  InventoryErrorCode,
  ScanErrorCode,
  UninstallStatus,
  UninstallFailure,
  ResidualType,
} from "../api";

// PT-PT por chave (proposta da arquitetura, secção 5). Os códigos vêm do Rust
// e são mapeados aqui — nada de texto do sistema em inglês na interface.
export const DELETE_STATUS_MESSAGES: Record<DeleteStatus, string> = {
  deleted: "Item apagado.",
  protected: "Caminho protegido do Windows — nunca é apagado.",
  permissionDenied: "Sem permissão para apagar.",
  inUse: "Em uso por outro programa.",
  notFound: "Já não existe.",
  failed: "Não foi possível apagar.",
};

export const INVENTORY_ERROR_MESSAGES: Record<InventoryErrorCode, string> = {
  accessDenied: "Sem permissão para ler o registo de programas instalados.",
  io: "Não foi possível ler o registo de programas instalados.",
};

// Textos do ecrã Programas Instalados (etapa 3).
export const PROGRAMS_MESSAGES = {
  loading: "A ler os programas instalados…",
  empty: "Nenhum programa encontrado no registo do Windows.",
  noMatches: "Nenhum programa corresponde à pesquisa.",
  searchLabel: "Pesquisar por nome, editora ou versão",
  searchPlaceholder: "Pesquisar…",
  notAvailable: "não disponível",
  tableCaption: "Programas instalados neste computador",
  columns: {
    name: "Nome",
    publisher: "Editora",
    version: "Versão",
    installDate: "Data de instalação",
    actions: "Ações",
  },
  summary: (total: number) =>
    `${total} ${total === 1 ? "programa instalado" : "programas instalados"}`,
  filteredSummary: (shown: number, total: number) =>
    `${shown} de ${total} programas correspondem à pesquisa`,
};

export const SCAN_ERROR_MESSAGES: Record<ScanErrorCode, string> = {
  invalidPath: "Caminho inválido.",
  notFound: "Caminho não encontrado.",
  notADirectory: "O caminho não é uma pasta.",
  accessDenied: "Sem permissão para ler esta pasta.",
  io: "Não foi possível ler o caminho.",
};

// Etapa 4: Desinstalação e resíduos (FR-02/03/04)

export const UNINSTALL_STATUS_MESSAGES: Record<UninstallStatus, string> = {
  success: "Desinstalação concluída com sucesso.",
  failed: "A desinstalação falhou.",
  noUninstallString:
    "Este programa não tem desinstalador oficial registado.",
};

export const UNINSTALL_FAILURE_MESSAGES: Record<
  UninstallFailure,
  (exitCode: number | null) => string
> = {
  invalidCommand: () => "Comando de desinstalação inválido.",
  spawnFailed: () => "Não foi possível iniciar o desinstalador oficial.",
  nonZeroExit: (code) =>
    `O desinstalador terminou com o código ${code ?? "?"}.`,
  terminatedWithoutCode: () =>
    "O desinstalador terminou sem código de saída.",
  timeout: () => "Tempo esgotado à espera do desinstalador.",
};

export const RESIDUAL_TYPE_LABELS: Record<ResidualType, string> = {
  programFilesFolder: "Pasta em Program Files",
  programFiles86Folder: "Pasta em Program Files (x86)",
  localAppDataFolder: "Pasta em AppData\\Local",
  roamingAppDataFolder: "Pasta em AppData\\Roaming",
  registryUninstallKey: "Chave de registo órfã",
};

export const UNINSTALL_MESSAGES = {
  uninstallButton: "Desinstalar",
  confirmUninstallButton: "Confirmar desinstalação",
  cancelButton: "Cancelar",
  closePanelButton: "Fechar",
  uninstalling: "A executar o desinstalador oficial…",
  findResidualsButton: "Procurar resíduos",
  detectingResiduals: "A detetar resíduos…",
  noResiduals: "Nenhum resíduo detetado.",
  residualsFor: (name: string) => `Resíduos de «${name}»`,
  previewTotal: (count: number, size: string) =>
    `Pré-visualização: ${count} ${count === 1 ? "item" : "itens"} · ${size} a libertar`,
  deleteSelectedButton: "Apagar selecionados",
  confirmTitle: "Confirmar remoção",
  confirmBody: (count: number, size: string) =>
    `Vai apagar ${count} ${count === 1 ? "item" : "itens"} (${size}). Tens a certeza?`,
  confirmDeleteButton: "Confirmar e apagar",
  deleting: "A apagar…",
  reportTitle: "Relatório da remoção",
  reportSummary: (deleted: number, failed: number) =>
    `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"} · ${failed} ${failed === 1 ? "falha" : "falhas"}`,
};
