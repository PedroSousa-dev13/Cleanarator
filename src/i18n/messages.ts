import type { DeleteStatus, InventoryErrorCode, ScanErrorCode } from "../api";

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