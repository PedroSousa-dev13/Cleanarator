export const VIEWS = {
  dashboard: { label: "Visão geral", lede: "" },
  programas: {
    label: "Desinstalador",
    lede: "Seleciona um programa para o desinstalar e procurar resíduos.",
  },
  sistema: {
    label: "Limpeza do sistema",
    lede: "Revê os ficheiros temporários e as caches antes de os apagar.",
  },
  disco: {
    label: "Análise de disco",
    lede: "Explora as pastas e os ficheiros que ocupam mais espaço.",
  },
  developer: {
    label: "Developer",
    lede: "Analisa dependências, caches de compilação e imagens Docker.",
  },
  relatorio: {
    label: "Histórico",
    lede: "Consulta as operações desta sessão e exporta os resultados.",
  },
  settings: {
    label: "Definições",
    lede: "Personaliza o Cleanarator neste dispositivo.",
  },
};
export type ViewId = keyof typeof VIEWS;
