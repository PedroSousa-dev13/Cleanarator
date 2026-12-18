import type {
  DeleteStatus,
  InventoryErrorCode,
  ScanErrorCode,
  UninstallStatus,
  ResidualType,
  UninstallPhase,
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

// Etapa 4: Desinstalação e resíduos (FR-02, FR-03)

export const UNINSTALL_STATUS_MESSAGES: Record<UninstallStatus, string> = {
  success: "Desinstalação concluída com sucesso.",
  failed: "Desinstalação falhou.",
  noUninstallString: "Nenhuma string de desinstalação disponível.",
  userCancelled: "Desinstalação cancelada pelo utilizador.",
};

export const RESIDUAL_TYPE_LABELS: Record<ResidualType, string> = {
  programFilesFolder: "Pasta em Program Files",
  programFiles86Folder: "Pasta em Program Files (x86)",
  localAppDataFolder: "Pasta em AppData\\Local",
  roamingAppDataFolder: "Pasta em AppData\\Roaming",
  registryUninstallKey: "Chave de registo órfã",
};

export const UNINSTALL_PHASE_LABELS: Record<UninstallPhase, string> = {
  starting: "A iniciar...",
  running: "A executar desinstalador...",
  detectingResiduals: "A detetar resíduos...",
  complete: "Concluído",
};

export const UNINSTALL_MESSAGES = {
  loading: "A carregar programas...",
  uninstallButton: "Desinstalar",
  findResidualsButton: "Procurar resíduos",
  running: "A executar desinstalador oficial...",
  uninstallSuccess: "Desinstalação concluída com sucesso.",
  uninstallFailed: "Desinstalação falhou. Consulte o relatório para mais detalhes.",
  noUninstallString: "Este programa não tem um desinstalador oficial configurado.",
  detectingResiduals: "A detetar resíduos...",
  noResiduals: "Nenhum resíduo detetado.",
  residualsFound: "Resíduos detetados:",
  deleteSelected: "Apagar selecionados",
  cancel: "Cancelar",
  delete: "Apagar",
  deleting: "A apagar...",
  done: "Concluído",
  programStateLoading: "A carregar...",
  programStateUninstalling: "A desinstalar...",
  programStateResiduals: "Resíduos:",
  programStateNoUninstall: "Sem desinstalador",
};