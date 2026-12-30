// Isolated, in-memory dataset for the non-Tauri browser preview only.
import type {
  ActionCapability,
  CategoryReport,
  CleanCategoryId,
  DeleteItemResult,
  DeleteMode,
  Settings,
  SettingsLoadResult,
  DiagnosticExportInfo,
  ElevatedRunResult,
  DeveloperScanReport,
  DevRootReport,
  DockerReport,
  DevArtifactType,
  DiskReport,
  InstalledProgram,
  Residual,
  ScannedItem,
  UninstallResult,
  RegistryTarget,
  SnapshotCandidate,
  UninstallAnalysis,
  RunningProcess,
  TracedInstallResult,
  BeginSnapshotResult,
  CacheImpact,
  VhdxDisk,
  CompactRunResult,
  DiskScanMeta,
  DiskComparison,
  TypeUsage,
  FileTypeCategory,
  FolderDelta,
  FileDelta,
  AppCleanupReport,
  AppRuleRisk,
  AutoCleanupReport,
  AutoReportSummary,
  ScheduleInfo,
  ScheduleProfile,
  ScheduleRemoveResult,
  ScheduleRunResult,
  ScheduleSaveResult,
} from "./commands";
const MB = 1024 ** 2,
  GB = 1024 * MB;
const wait = () => new Promise((resolve) => setTimeout(resolve, 550));
const sizes = new Map<string, number>();
const removed = new Set<string>();
let freed = 0;
function item(
  path: string,
  mb: number,
  kind: "file" | "directory" = "directory",
) {
  const sizeBytes = mb * MB;
  sizes.set(path, sizeBytes);
  return { path, sizeBytes, kind };
}
const remaining = ({ path }: { path: string }) => !removed.has(path);

const DEMO_SCHEDULE_DEFAULT: ScheduleProfile = {
  enabled: false,
  frequency: "daily",
  weekday: null,
  time: "09:00",
  categories: ["userTemp", "browserCache"],
  deleteMode: "recycle",
};

const demoSettings: Settings = {
  schema_version: 1,
  migratedLegacy: true,
  lightTheme: false,
  autoScan: true,
  developerRoots: [],
  exclusions: [],
  rememberHistory: false,
  history: [],
  schedule: { ...DEMO_SCHEDULE_DEFAULT },
  restorePoints: false,
  restoreMinItems: 50,
  restoreMinBytes: 1024 * 1024 * 1024,
};

const normKey = (value: string) =>
  value.replace(/\//g, "\\").toLowerCase().split("\\").filter(Boolean);

function isExcludedDemo(path: string): boolean {
  const target = normKey(path);
  return demoSettings.exclusions.some((raw) => {
    const prefix = normKey(raw);
    return prefix.length > 0 && target.length > 0 && (
      prefix.every((seg, i) => seg === target[i]) ||
      target.every((seg, i) => seg === prefix[i])
    );
  });
}

function sanitizeDemoSettings(input: Settings): Settings {
  const cleanList = (arr: string[]) => [
    ...new Map(arr.map((x) => [x.trim().toLowerCase(), x.trim()])).values(),
  ].filter((x) => x.length > 0).slice(0, 500);
  return {
    schema_version: 1,
    migratedLegacy: input.migratedLegacy,
    lightTheme: input.lightTheme,
    autoScan: input.autoScan,
    developerRoots: cleanList(input.developerRoots),
    exclusions: cleanList(input.exclusions),
    rememberHistory: input.rememberHistory,
    history: input.history.slice(0, 20),
    schedule: input.schedule ?? { ...DEMO_SCHEDULE_DEFAULT },
    restorePoints: !!input.restorePoints,
    restoreMinItems: Number.isFinite(input.restoreMinItems) ? Math.max(1, Math.round(input.restoreMinItems)) : 50,
    restoreMinBytes: Number.isFinite(input.restoreMinBytes) ? Math.max(0, Math.round(input.restoreMinBytes)) : 1024 * 1024 * 1024,
  };
}

export async function loadSettings(): Promise<SettingsLoadResult> {
  return {
    settings: {
      ...demoSettings,
      developerRoots: [...demoSettings.developerRoots],
      exclusions: [...demoSettings.exclusions],
      history: [...demoSettings.history],
    },
    warning: null,
  };
}

export async function saveSettings(input: Settings): Promise<Settings> {
  const clean = sanitizeDemoSettings(input);
  Object.assign(demoSettings, clean);
  return {
    ...clean,
    developerRoots: [...clean.developerRoots],
    exclusions: [...clean.exclusions],
    history: [...clean.history],
    schedule: { ...clean.schedule, categories: [...clean.schedule.categories] },
  };
}

export async function exportDiagnostics(path: string): Promise<DiagnosticExportInfo> {
  await wait();
  return { path, fileCount: 3, totalBytes: 48_128 };
}
const apps: [string, string, string, number][] = [
  ["7-Zip", "Igor Pavlov", "24.09", 8],
  ["Adobe Acrobat", "Adobe", "25.1", 1840],
  ["Audacity", "Muse Group", "3.7.3", 295],
  ["Blender", "Blender Foundation", "4.4", 1750],
  ["Discord", "Discord Inc.", "1.0.9", 560],
  ["Docker Desktop", "Docker Inc.", "4.41", 3100],
  ["Figma", "Figma Inc.", "125.6", 682],
  ["Git", "The Git Development Community", "2.49", 342],
  ["Google Chrome", "Google LLC", "136.0", 920],
  ["Microsoft 365", "Microsoft Corporation", "16.0", 4500],
  ["Mozilla Firefox", "Mozilla", "138.0", 316],
  ["Notion", "Notion Labs", "4.7", 521],
  ["OBS Studio", "OBS Project", "31.0", 447],
  ["Postman", "Postman Inc.", "11.0", 672],
  ["Slack", "Slack Technologies", "4.43", 469],
  ["Spotify", "Spotify AB", "1.2.62", 282],
  ["Steam", "Valve Corporation", "2.10", 527],
  ["Visual Studio Code", "Microsoft Corporation", "1.99", 405],
  ["VLC media player", "VideoLAN", "3.0.21", 182],
  ["Zoom Workplace", "Zoom", "6.4", 732],
];
let programs: InstalledProgram[] = apps.map(
  ([name, publisher, version, mb], i) => ({
    name,
    publisher,
    version,
    sizeBytes: mb * MB,
    installDate: `2025-${String((i % 12) + 1).padStart(2, "0")}-${10 + (i % 18)}`,
    // Figma não tem desinstalador oficial registado → exercita a limpeza forçada.
    uninstallString:
      name === "Figma" ? null : `"C:\\Program Files\\${name}\\uninstall.exe"`,
    quietUninstallString: null,
    installLocation: `C:\\Program Files\\${name}`,
    displayIcon: `C:\\Program Files\\${name}\\${name}.exe`,
  }),
);
export async function inventory() {
  return programs;
}
export async function uninstall(command: string): Promise<UninstallResult> {
  await wait();
  const app = programs.find((p) => p.uninstallString === command);
  freed += app?.sizeBytes ?? 0;
  programs = programs.filter((p) => p !== app);
  return { status: "success", exitCode: 0, failure: null };
}
export async function residuals(
  name: string,
  publisher?: string | null,
  installLocation?: string | null,
  installed = false,
): Promise<Residual[]> {
  await wait();
  const uninstallKey = `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${name}`;
  const entries: Residual[] = [
    {
      ...item(`C:\\Users\\Alex\\AppData\\Local\\${name}`, 164),
      residualType: "localAppDataFolder",
      requiresAdmin: false,
      removable: true,
    },
    {
      ...item(`C:\\Program Files\\${name}`, 32),
      residualType: "programFilesFolder",
      requiresAdmin: true,
      removable: true,
    },
    {
      path: uninstallKey,
      residualType: "registryUninstallKey",
      sizeBytes: 0,
      requiresAdmin: false,
      removable: true,
      registry: { kind: "key", path: uninstallKey },
    },
  ];
  if (installLocation) {
    const existing = entries.findIndex(
      (entry) => entry.path.toLowerCase() === installLocation.toLowerCase(),
    );
    if (existing >= 0) {
      entries[existing] = {
        ...entries[existing],
        residualType: "installLocationFolder",
        requiresAdmin: true,
        removable: !installed,
      };
    } else {
      entries.push({
        ...item(installLocation, 48),
        residualType: "installLocationFolder",
        requiresAdmin: true,
        removable: !installed,
      });
    }
  }
  if (publisher) {
    entries.push({
      ...item(`C:\\ProgramData\\${publisher.split(",")[0].trim()}`, 12),
      residualType: "publisherFolder",
      requiresAdmin: true,
      removable: true,
    });
  }
  return entries.filter(remaining);
}
let first = true;
export async function system(): Promise<CategoryReport[]> {
  if (!first) await wait();
  first = false;
  function group(
    id: CleanCategoryId,
    base: string,
    files: [string, number, number][],
    requiresAdmin = false,
  ): CategoryReport {
    const all = files
      .map(([file, mb, count]) => ({
        ...item(base + "\\" + file, mb, count === 1 ? "file" : "directory"),
        count,
        protected: false,
        requiresAdmin,
        excluded: isExcludedDemo(base + "\\" + file),
      }))
      .filter(remaining);
    return {
      id,
      requiresAdmin,
      locations: [base],
      items: all,
      fileCount: all.reduce((a, x) => a + x.count, 0),
      totalBytes: all.reduce((a, x) => a + x.sizeBytes, 0),
      error: null,
    };
  }
  const local = "C:\\Users\\Alex\\AppData\\Local";
  return [
    group("userTemp", local + "\\Temp", [
      ["Setup", 2100, 1230],
      ["Install.tmp", 300, 1],
      ["Logs", 956, 435],
      ["PackageCache", 1540, 1152],
    ]),
    group("browserCache", local, [
      ["Google\\Chrome\\User Data\\Default\\Cache", 2860, 5136],
      ["Microsoft\\Edge\\User Data\\Default\\Cache", 1320, 1540],
      ["Mozilla\\Firefox\\Profiles\\Default\\cache2\\entries", 642, 1268],
    ]),
    group("recycleBin", "C:\\$Recycle.Bin\\S-1-5-21", [
      ["$R4EX.zip", 2028, 1],
      ["$RC9W", 952, 85],
    ]),
    group("systemTemp", "C:\\Windows\\Temp", [["Logs", 870, 182]], true),
    group(
      "windowsUpdateTemp",
      "C:\\Windows\\SoftwareDistribution",
      [["Download", 1940, 113]],
      true,
    ),
  ];
}
export async function globalCaches(): Promise<DevRootReport[]> {
  await wait();
  const now = Date.now();
  const day = 86_400_000;
  const dirs: [DevArtifactType, string, number, CacheImpact, boolean, number][] = [
    ["cargoArchives", ".cargo\\registry\\cache", 1380, "redownload", false, 2],
    ["cargoSources", ".cargo\\registry\\src", 3410, "redownload", false, 2],
    ["npmCache", "AppData\\Local\\npm-cache\\_cacache", 1720, "redownload", false, 4],
    ["npxCache", "AppData\\Local\\npm-cache\\_npx", 210, "redownload", true, 10],
    ["electronCache", "AppData\\Local\\electron\\Cache", 310, "redownload", true, 15],
    ["cypressCache", "AppData\\Local\\Cypress\\Cache", 430, "redownload", true, 20],
    ["pnpmStore", "AppData\\Local\\pnpm\\store", 812, "redownload", false, 9],
    ["pipCache", "AppData\\Local\\pip\\Cache", 560, "redownload", false, 15],
    ["gradleCache", ".gradle\\caches", 2230, "redownload", false, 21],
    ["nugetCache", "AppData\\Local\\NuGet\\v3-cache", 302, "redownload", false, 40],
    ["goBuildCache", "AppData\\Local\\go-build", 940, "safe", false, 1],
    ["goModCache", "go\\pkg\\mod", 2650, "redownload", false, 30],
    ["composerCache", "AppData\\Local\\Composer\\cache", 480, "redownload", false, 60],
    ["mavenRepository", ".m2\\repository", 3120, "redownload", false, 90],
    ["condaPackages", "miniconda3\\pkgs", 4870, "redownload", false, 120],
    ["huggingFaceCache", ".cache\\huggingface\\hub", 8640, "manualOnly", false, 45],
    ["ollamaModels", ".ollama\\models", 12300, "manualOnly", true, 6],
    ["nugetPackages", ".nuget\\packages", 1920, "redownload", false, 75],
    ["playwrightBrowsers", "AppData\\Local\\ms-playwright", 2210, "redownload", false, 10],
    ["puppeteerCache", ".cache\\puppeteer", 640, "redownload", false, 55],
    ["bunCache", "AppData\\Local\\bun\\install\\cache", 420, "redownload", false, 8],
    ["denoCache", "AppData\\Local\\deno\\cache", 780, "redownload", false, 12],
    ["uvCache", "AppData\\Local\\uv\\cache", 350, "redownload", false, 3],
    ["poetryCache", "AppData\\Roaming\\pypoetry\\Cache", 260, "redownload", false, 25],
    ["vsCodeCachedData", "AppData\\Roaming\\Code\\CachedData", 510, "safe", true, 1],
    ["vcpkgCache", "AppData\\Local\\vcpkg", 1980, "redownload", false, 40],
    ["conanCache", ".conan2\\p", 1120, "redownload", false, 33],
    ["cmakeCache", "AppData\\Local\\CMake\\Cache", 190, "safe", false, 18],
    ["nodeGypCache", "AppData\\Local\\node-gyp", 140, "redownload", false, 50],
    ["dockerBuildxCache", "AppData\\Local\\Docker\\buildx", 2340, "safe", true, 2],
    ["androidBuildCache", "AppData\\Local\\Android\\build-cache", 890, "safe", false, 14],
  ];
  return dirs
    .map(([artifactType, suffix, size, impact, requiresClose, ageDays]) => {
      const path = "C:\\Users\\Demo\\" + suffix;
      const manual = impact === "manualOnly";
      const excluded = isExcludedDemo(path);
      const removal = excluded
        ? ({ code: "notRemovable", reason: "excluded" } as const)
        : manual
          ? ({ code: "notRemovable", reason: "manualConfirmation" } as const)
          : ({ code: "filesystem" } as const);
      return {
        path,
        error: null,
        artifacts: [
          {
            ...item(path, size),
            artifactType,
            protected: false,
            removal,
            impact,
            requiresClose,
            lastModifiedMs: now - ageDays * day,
            requiresAdmin: false,
          },
        ],
      };
    })
    .filter(remaining);
}

export async function docker(): Promise<DockerReport> {
  await wait();
  return {
    available: true,
    reason: null,
    detail: null,
    summary: {
      images: { sizeBytes: 6_400_000_000, reclaimableBytes: 640_000_000 },
      containers: { sizeBytes: 320_000_000, reclaimableBytes: 20_000_000 },
      localVolumes: { sizeBytes: 3_600_000_000, reclaimableBytes: 1_050_000_000 },
      buildCache: { sizeBytes: 2_400_000_000, reclaimableBytes: 1_200_000_000 },
    },
    danglingImages: [
      {
        ...item("sha256:demo-api", 610),
        artifactType: "dockerImage" as const,
        protected: false,
        removal: { code: "dockerImage" as const },
        impact: "safe" as const,
        requiresClose: false,
        lastModifiedMs: null,
        requiresAdmin: false,
      },
    ].filter(remaining),
    buildCache: [
      {
        ...item("bc-demo-01", 1200),
        artifactType: "dockerBuildCache" as const,
        protected: false,
        removal: { code: "dockerBuildCache" as const },
        impact: "safe" as const,
        requiresClose: false,
        lastModifiedMs: null,
        requiresAdmin: false,
      },
      {
        ...item("bc-demo-02", 340),
        artifactType: "dockerBuildCache" as const,
        protected: false,
        removal: { code: "dockerBuildCache" as const },
        impact: "safe" as const,
        requiresClose: false,
        lastModifiedMs: null,
        requiresAdmin: false,
      },
    ].filter(remaining),
    unusedVolumes: [
      {
        ...item("base-dados-local", 345),
        artifactType: "dockerVolume",
        protected: false,
        removal: { code: "notRemovable", reason: "manualConfirmation" },
        impact: "manualOnly" as const,
        requiresClose: false,
        lastModifiedMs: null,
        requiresAdmin: false,
      },
    ],
  };
}

export async function suggestRoots(roots: string[]): Promise<string[]> {
  await wait();
  const candidates = [
    "C:\\Users\\Demo\\source",
    "C:\\Users\\Demo\\AndroidStudioProjects",
    "C:\\Users\\Demo\\Documents\\GitLab",
    "C:\\Users\\Demo\\Documents\\GitHub",
    "C:\\Users\\Demo\\repos",
    "C:\\Projetos",
  ];
  const norm = (p: string) => p.toLowerCase().replace(/\//g, "\\").replace(/\\+$/, "") + "\\";
  const existing = roots.map(norm);
  return candidates.filter(
    (p) => !existing.some((r) => norm(p).startsWith(r) || r.startsWith(norm(p))),
  );
}

export async function developer(roots: string[]): Promise<DeveloperScanReport> {
  await wait();
  const now = Date.now();
  const day = 86_400_000;
  const meta: Record<
    string,
    { impact: CacheImpact; requiresClose: boolean; ageDays: number }
  > = {
    dotnetObj: { impact: "safe", requiresClose: true, ageDays: 15 },
    angularCache: { impact: "safe", requiresClose: true, ageDays: 4 },
    nextCache: { impact: "safe", requiresClose: false, ageDays: 3 },
    pythonBytecode: { impact: "safe", requiresClose: false, ageDays: 12 },
    nodeModules: { impact: "redownload", requiresClose: false, ageDays: 45 },
    rustTarget: { impact: "safe", requiresClose: false, ageDays: 190 },
    unityLibrary: { impact: "redownload", requiresClose: true, ageDays: 200 },
  };
  return {
    roots: roots.map((path) => ({
      path,
      error: null,
      artifacts: (
        [
          {
            ...item(path + "\\service\\obj", 375),
            artifactType: "dotnetObj",
          },
          {
            ...item(path + "\\client\\.angular\\cache", 415),
            artifactType: "angularCache",
          },
          {
            ...item(path + "\\web\\.next\\cache", 865),
            artifactType: "nextCache",
          },
          {
            ...item(path + "\\api\\__pycache__", 39),
            artifactType: "pythonBytecode",
          },
          {
            ...item(path + "\\web\\node_modules", 684),
            artifactType: "nodeModules",
          },
          {
            ...item(path + "\\core\\target", 2300),
            artifactType: "rustTarget",
          },
          {
            ...item(path + "\\game\\Library", 1450),
            artifactType: "unityLibrary",
          },
        ] as const
      )
        .filter(remaining)
        .map((a) => {
          const info = meta[a.artifactType];
          return {
            ...a,
            protected: false,
            removal: isExcludedDemo(a.path)
              ? ({ code: "notRemovable", reason: "excluded" } as const)
              : ({ code: "filesystem" } as const),
            impact: info.impact,
            requiresClose: info.requiresClose,
            lastModifiedMs: now - info.ageDays * day,
            requiresAdmin: false,
          };
        }),
    })),
    docker: null,
  };
}
export async function remove(
  paths: string[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  await wait();
  return paths.map((path) => {
    const sizeBytes = sizes.get(path) ?? 0;
    if (isExcludedDemo(path)) {
      return { path, freedBytes: 0, sizeBytes, status: "protected", reason: "excludedByUser" as const };
    }
    if (mode === "simulate") {
      // Simulação: devolve o que faria sem mutar o dataset nem o disco livre.
      return { path, freedBytes: 0, sizeBytes, status: "simulated" };
    }
    if (mode === "recycle" && /(^|[\\/])\$recycle\.bin([\\/]|$)/i.test(path)) {
      return { path, freedBytes: 0, sizeBytes, status: "failed", reason: "requiresPermanent" as const };
    }
    if (mode === "recycle") {
      // Movido para a Reciclagem: sai da pasta de origem mas não liberta disco.
      removed.add(path);
      return { path, freedBytes: 0, sizeBytes, status: "recycled" };
    }
    // Permanente (ou item que já estava na Reciclagem): liberta espaço.
    removed.add(path);
    freed += sizeBytes;
    return {
      path,
      freedBytes: sizeBytes,
      sizeBytes,
      status: "deleted",
      reason: null,
    };
  });
}

export async function removeRegistry(
  targets: RegistryTarget[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  await wait();
  return targets.map((target) => {
    const path =
      target.kind === "key" ? target.path : `${target.key}\\${target.name}`;
    const excluded =
      isExcludedDemo(path) ||
      (target.kind === "value" && isExcludedDemo(target.key));
    if (excluded) {
      return { path, freedBytes: 0, sizeBytes: 0, status: "protected", reason: "excludedByUser" as const };
    }
    if (mode === "simulate") {
      return { path, freedBytes: 0, sizeBytes: 0, status: "simulated" };
    }
    removed.add(path);
    return {
      path,
      freedBytes: 0,
      sizeBytes: 0,
      status: "deleted",
      reason: "registryBackupSaved" as const,
    };
  });
}

export async function removeDocker(
  ids: string[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  await wait();
  return ids.map((path) => {
    if (mode === "simulate") {
      return { path, freedBytes: 0, sizeBytes: 0, status: "simulated" };
    }
    removed.add(path);
    return {
      path,
      freedBytes: 0,
      sizeBytes: 0,
      status: "deleted",
      reason: "dockerPermanent" as const,
    };
  });
}

export async function removeDockerBuildCache(
  ids: string[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  return removeDocker(ids, mode);
}

export async function enableVhdxSparse(disk: VhdxDisk): Promise<boolean> {
  await wait();
  return disk.kind === "wsl" && disk.sparseSupported === true;
}

export async function getRestorePointStatus(): Promise<import("./commands").RestorePointStatusReport> {
  return {
    protection: "enabled",
    featureEnabled: demoSettings.restorePoints,
    requiresAdmin: true,
    minItems: demoSettings.restoreMinItems,
    minBytes: demoSettings.restoreMinBytes,
    sessionIntervalMinutes: 1440,
  };
}

export async function createRestorePoint(
  _description: string,
): Promise<import("./commands").RestorePointStatus> {
  if (!demoSettings.restorePoints) return "skipped";
  return "created";
}

export async function elevatedDelete(
  paths: string[],
  registryTargets: RegistryTarget[],
  mode: DeleteMode,
  restorePoint?: { description: string } | null,
): Promise<ElevatedRunResult> {
  if (mode === "simulate") {
    return { status: "invalidJob", results: [], restorePoint: null };
  }
  const restoreOutcome = restorePoint
    ? demoSettings.restorePoints
      ? ("created" as const)
      : ("skipped" as const)
    : null;
  const results = [
    ...(await remove(paths, mode)),
    ...(await removeRegistry(registryTargets, mode)),
  ];
  return { status: "completed", results, restorePoint: restoreOutcome };
}

export async function actionCapabilities(): Promise<ActionCapability[]> {
  return [
    { action: "userTemp", requiresAdmin: false },
    { action: "systemTemp", requiresAdmin: true },
    { action: "windowsUpdateTemp", requiresAdmin: true },
    { action: "browserCache", requiresAdmin: false },
    { action: "recycleBin", requiresAdmin: false },
    { action: "developerCache", requiresAdmin: false },
    { action: "programFilesResidual", requiresAdmin: true },
    { action: "registryHkcuResidual", requiresAdmin: false },
    { action: "registryHklmResidual", requiresAdmin: true },
  ];
}
export const capacity = () => ({
  root: "C:\\",
  totalBytes: 512 * GB,
  freeBytes: 164 * GB + freed,
});
function demoTypeFor(path: string): FileTypeCategory {
  const ext = path.toLowerCase().split(".").pop() ?? "";
  if (["mp4", "mkv", "avi", "mov", "webm"].includes(ext)) return "video";
  if (["jpg", "jpeg", "png", "gif", "webp"].includes(ext)) return "image";
  if (["iso", "img", "vhdx", "vhd"].includes(ext)) return "iso";
  if (["zip", "rar", "7z", "tar", "gz", "msi"].includes(ext)) return "archive";
  if (["dmp"].includes(ext)) return "memoryDump";
  if (["mp3", "wav", "flac"].includes(ext)) return "audio";
  if (["pdf", "doc", "docx", "txt", "md"].includes(ext)) return "document";
  if (["exe", "dll", "sys"].includes(ext)) return "executable";
  if (["rs", "ts", "tsx", "js", "py", "json"].includes(ext)) return "code";
  return "other";
}

interface DemoScanSummary extends DiskScanMeta {
  folders: ScannedItem[];
  largest: ScannedItem[];
}

const demoScans: DemoScanSummary[] = [];
let demoScanCounter = 0;

function seedDemoScans() {
  if (demoScans.length > 0) return;
  const now = Date.now();
  const day = 86_400_000;
  const names = [
    "Users",
    "Program Files",
    "Windows",
    "ProgramData",
    "Program Files (x86)",
    "Projetos",
    "Backups",
  ];
  const files = [
    "Users\\Alex\\Videos\\Férias.mp4",
    "Users\\Alex\\Downloads\\Linux.iso",
    "Users\\Alex\\Documentos\\Arquivo.zip",
    "Program Files\\Steam\\Games.pak",
  ];
  const seed = (
    ageDays: number,
    folderGb: number[],
    fileGb: number[],
    fileCount: number,
  ) => {
    const folders: ScannedItem[] = names.map((name, i) => ({
      path: `C:\\${name}`,
      kind: "directory" as const,
      sizeBytes: Math.floor(folderGb[i] * GB),
    }));
    const largest: ScannedItem[] = files.map((name, i) => ({
      path: `C:\\${name}`,
      kind: "file" as const,
      sizeBytes: Math.floor(fileGb[i] * GB),
    }));
    demoScans.push({
      id: `demo-scan-${++demoScanCounter}`,
      root: "C:\\",
      scannedAtMs: now - ageDays * day,
      totalBytes: folders.reduce((sum, f) => sum + f.sizeBytes, 0),
      fileCount,
      backend: "walk",
      folders,
      largest,
    });
  };
  seed(3, [128, 78, 44, 24, 17, 10, 6], [36, 20, 9, 14], 16);
  seed(1, [142, 82, 47, 26, 18, 13, 8], [60, 28, 12, 22], 16);
}

export async function listDiskScans(): Promise<DiskScanMeta[]> {
  seedDemoScans();
  return demoScans
    .map(({ folders: _folders, largest: _largest, ...meta }) => meta)
    .sort((a, b) => b.scannedAtMs - a.scannedAtMs);
}

export async function compareDiskScans(
  fromId: string,
  toId: string,
): Promise<DiskComparison> {
  await wait();
  seedDemoScans();
  const from = demoScans.find((scan) => scan.id === fromId);
  const to = demoScans.find((scan) => scan.id === toId);
  if (!from || !to) throw { code: "scanNotFound" };
  const folderMap = new Map<
    string,
    { path: string; fromBytes: number; toBytes: number }
  >();
  for (const item of from.folders) {
    folderMap.set(item.path.toLowerCase(), {
      path: item.path,
      fromBytes: item.sizeBytes,
      toBytes: 0,
    });
  }
  for (const item of to.folders) {
    const key = item.path.toLowerCase();
    const entry = folderMap.get(key) ?? {
      path: item.path,
      fromBytes: 0,
      toBytes: 0,
    };
    entry.toBytes = item.sizeBytes;
    folderMap.set(key, entry);
  }
  const folders: FolderDelta[] = [...folderMap.values()]
    .map((entry) => ({ ...entry, deltaBytes: entry.toBytes - entry.fromBytes }))
    .filter((entry) => entry.deltaBytes !== 0)
    .sort((a, b) => Math.abs(b.deltaBytes) - Math.abs(a.deltaBytes))
    .slice(0, 200);
  const fileMap = new Map<
    string,
    { path: string; fromBytes: number; toBytes: number }
  >();
  for (const item of from.largest) {
    fileMap.set(item.path.toLowerCase(), {
      path: item.path,
      fromBytes: item.sizeBytes,
      toBytes: 0,
    });
  }
  for (const item of to.largest) {
    const key = item.path.toLowerCase();
    const entry = fileMap.get(key) ?? {
      path: item.path,
      fromBytes: 0,
      toBytes: 0,
    };
    entry.toBytes = item.sizeBytes;
    fileMap.set(key, entry);
  }
  const grownFiles: FileDelta[] = [...fileMap.values()]
    .map((entry) => ({ ...entry, deltaBytes: entry.toBytes - entry.fromBytes }))
    .filter((entry) => entry.deltaBytes > 0)
    .sort((a, b) => b.deltaBytes - a.deltaBytes)
    .slice(0, 50);
  const meta = ({
    folders: _folders,
    largest: _largest,
    ...rest
  }: DemoScanSummary): DiskScanMeta => rest;
  return {
    root: to.root,
    from: meta(from),
    to: meta(to),
    totalDeltaBytes: to.totalBytes - from.totalBytes,
    fileCountDelta: to.fileCount - from.fileCount,
    folders,
    grownFiles,
  };
}

export async function disk(path: string, browsing = false): Promise<DiskReport> {
  if (!browsing) await wait();
  seedDemoScans();
  const folders = [
    "Users",
    "Program Files",
    "Windows",
    "ProgramData",
    "Program Files (x86)",
    "Projetos",
    "Backups",
  ];
  const groups = [
    [
      "Alex\\Videos\\Férias.mp4",
      "Alex\\Downloads\\Linux.iso",
      "Alex\\Documentos\\Arquivo.zip",
    ],
    ["Steam\\Games.exe", "Adobe\\assets.png", "Microsoft\\Office.pdf"],
    ["System32\\system.dmp", "Installer\\update.msi"],
    ["Packages\\data.mp3", "Cache\\cache.bin"],
    ["Common Files\\data.bin", "Apps\\assets.pak"],
    ["app\\target\\build.rs", "web\\public\\video.mp4"],
    ["2025.zip", "2024.zip"],
  ];
  const totals = [
    146 * GB,
    84 * GB,
    48 * GB,
    27 * GB,
    19 * GB,
    15 * GB,
    9 * GB,
  ];
  const files: ScannedItem[] = groups.flatMap((group, i) =>
    group.map((name, j) => ({
      path: `C:\\${folders[i]}\\${name}`,
      sizeBytes: Math.floor(
        (totals[i] * (group.length - j) * 2) /
          (group.length * (group.length + 1)),
      ),
      kind: "file" as const,
      protected: false,
      excluded: isExcludedDemo(`C:\\${folders[i]}\\${name}`),
    })),
  );
  const prefix = path.endsWith("\\") ? path : path + "\\";
  const isUnderRemoved = (p: string) => {
    const n = p.toLowerCase().replace(/[/]/g, "\\");
    return [...removed].some((r) => {
      const rn = r.toLowerCase().replace(/[/]/g, "\\").replace(/\\+$/, "");
      return n === rn || n.startsWith(rn + "\\");
    });
  };
  const scoped = files.filter(
    (f) => f.path.startsWith(prefix) && !isUnderRemoved(f.path),
  );
  const largest = scoped
    .filter((f) => f.path.startsWith(prefix))
    .sort((a, b) => b.sizeBytes - a.sizeBytes);
  const children = new Map<string, ScannedItem>();
  for (const file of largest) {
    const child = prefix + file.path.slice(prefix.length).split("\\")[0];
    children.set(child, {
      path: child,
      kind: child === file.path ? "file" : "directory",
      sizeBytes: (children.get(child)?.sizeBytes ?? 0) + file.sizeBytes,
    });
  }
  const items = [...children.values()].sort((a, b) => b.sizeBytes - a.sizeBytes);
  for (const entry of [...items, ...scoped]) {
    entry.protected = /^C:\\Windows(\\|$)/i.test(entry.path);
    entry.excluded = isExcludedDemo(entry.path);
    sizes.set(entry.path, entry.sizeBytes);
  }
  const byTypeMap = new Map<FileTypeCategory, TypeUsage>();
  for (const file of scoped) {
    const category = demoTypeFor(file.path);
    const usage = byTypeMap.get(category) ?? {
      category,
      bytes: 0,
      fileCount: 0,
    };
    usage.bytes += file.sizeBytes;
    usage.fileCount += 1;
    byTypeMap.set(category, usage);
  }
  const byType = [...byTypeMap.values()].sort((a, b) => b.bytes - a.bytes);
  const report: DiskReport = {
    items,
    largest,
    totalBytes: scoped.reduce((a, b) => a + b.sizeBytes, 0),
    fileCount: scoped.length,
    skipped: 0,
    omitted: 0,
    backend: browsing ? "cached" : "walk",
    cacheHits: browsing ? 1 : 0,
    cacheMisses: browsing ? 0 : items.length,
    byType,
  };
  if (browsing) return report;
  demoScans.push({
    id: `demo-scan-${++demoScanCounter}`,
    root: path,
    scannedAtMs: Date.now(),
    totalBytes: report.totalBytes,
    fileCount: report.fileCount,
    backend: "walk",
    folders: items,
    largest: largest.slice(0, 100),
  });
  if (demoScans.length > 20) demoScans.splice(0, demoScans.length - 20);
  return report;
}

// M3.1 — WSL2 e Docker Desktop (compactação simulada; nunca apaga)

let vhdxDisks: VhdxDisk[] = [
  {
    id: "vhdx-ubuntu",
    label: "Ubuntu22.04LTS",
    path: "C:\\Users\\Alex\\AppData\\Local\\Packages\\CanonicalGroupLimited.Ubuntu22.04LTS_79rhkp1fndgsc\\LocalState\\ext4.vhdx",
    sizeBytes: Math.round(18.4 * GB),
    kind: "wsl",
    distroName: "Ubuntu-22.04",
    distroState: "Stopped",
    sparseSupported: true,
  },
  {
    id: "vhdx-docker",
    label: "Docker Desktop",
    path: "C:\\Users\\Alex\\AppData\\Local\\Docker\\wsl\\disk\\docker_data.vhdx",
    sizeBytes: Math.round(34.2 * GB),
    kind: "dockerDesktop",
  },
];

export async function listVhdxDisks(): Promise<VhdxDisk[]> {
  await wait();
  return vhdxDisks.map((disk) => ({ ...disk }));
}

export async function compactVhdx(disk: VhdxDisk): Promise<CompactRunResult> {
  await wait();
  const existing = vhdxDisks.find((candidate) => candidate.path === disk.path);
  if (!existing) {
    return {
      status: "invalidDisk",
      diskId: disk.id,
      path: disk.path,
      strategy: "diskpart",
      beforeBytes: disk.sizeBytes,
      afterBytes: disk.sizeBytes,
      savedBytes: 0,
      steps: [],
    };
  }
  const before = existing.sizeBytes;
  const after = Math.round(before * 0.62);
  existing.sizeBytes = after;
  vhdxDisks = [...vhdxDisks];
  return {
    status: "completed",
    diskId: existing.id,
    path: existing.path,
    strategy: "diskpart",
    beforeBytes: before,
    afterBytes: after,
    savedBytes: before - after,
    steps: [
      ...(existing.kind === "wsl"
        ? [{ step: "wslShutdown" as const, ok: true, exitCode: 0 }]
        : []),
      { step: "diskpartCompact" as const, ok: true, exitCode: 0 },
    ],
  };
}

// M1.1/M1.2/M2.1/M2.2/M2.3/M2.4 — equivalentes de demonstração

const normName = (value: string) =>
  value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
let snapshotCounter = 0;
let traceCounter = 0;
const tracedProfiles = new Map<string, { id: string; programName: string }>();
const snapshotCandidates = new Map<string, SnapshotCandidate[]>();

function demoCandidates(
  programName: string,
  installLocation: string | null,
): SnapshotCandidate[] {
  const existing = snapshotCandidates.get(programName);
  if (existing) return existing.filter(remaining);
  const dataFolder = item(`C:\\ProgramData\\${programName}`, 74);
  const roamingFolder = item(
    `C:\\Users\\Alex\\AppData\\Roaming\\${programName}`,
    96,
  );
  const runKey = "HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run";
  const list: SnapshotCandidate[] = [
    {
      kind: "folder",
      path: dataFolder.path,
      group: "probably",
      requiresAdmin: true,
      manualOnly: false,
      sizeBytes: dataFolder.sizeBytes,
      firstSeenMs: Date.now(),
    },
    {
      kind: "folder",
      path: roamingFolder.path,
      group: "probably",
      requiresAdmin: false,
      manualOnly: false,
      sizeBytes: roamingFolder.sizeBytes,
      firstSeenMs: Date.now(),
    },
    {
      kind: "registryValue",
      path: `${runKey}\\${programName}`,
      keyPath: runKey,
      valueName: programName,
      group: "related",
      requiresAdmin: false,
      manualOnly: false,
      sizeBytes: 0,
      firstSeenMs: Date.now(),
    },
  ];
  if (installLocation && installLocation.length > 0) {
    list.push({
      kind: "folder",
      path: installLocation,
      group: "probably",
      requiresAdmin: true,
      manualOnly: false,
      sizeBytes: sizes.get(installLocation) ?? 48 * MB,
      firstSeenMs: Date.now(),
    });
  }
  snapshotCandidates.set(programName, list);
  return list;
}

export async function beginUninstallSnapshot(): Promise<BeginSnapshotResult> {
  await wait();
  snapshotCounter += 1;
  return { snapshotId: `demo-snapshot-${snapshotCounter}` };
}

export async function listRunningUnder(
  installLocation: string | null,
): Promise<RunningProcess[]> {
  if (!installLocation) return [];
  if (installLocation.includes("Docker Desktop")) {
    return [
      {
        pid: 4242,
        name: "Docker Desktop.exe",
        path: `${installLocation}\\Docker Desktop.exe`,
      },
    ];
  }
  return [];
}

export async function completeUninstallAnalysis(
  snapshotId: string,
  programName: string,
  installLocation: string | null,
): Promise<UninstallAnalysis> {
  await wait();
  const trace = tracedProfiles.get(normName(programName));
  return {
    snapshotId,
    source: trace ? "traced" : "snapshot",
    traceId: trace ? trace.id : null,
    candidates: demoCandidates(programName, installLocation),
    filteredCount: trace ? 0 : 2,
  };
}

export async function runTracedInstall(
  installerPath: string,
): Promise<TracedInstallResult> {
  await wait();
  const file = installerPath.split(/[\\/]/).pop() ?? "app-setup.exe";
  const programName = file.replace(/\\.(exe|msi|bat|cmd)$/i, "");
  traceCounter += 1;
  const id = `demo-trace-${traceCounter}`;
  tracedProfiles.set(normName(programName), { id, programName });
  if (!programs.some((p) => normName(p.name) === normName(programName))) {
    programs = [
      ...programs,
      {
        name: programName,
        publisher: "Demonstração",
        version: "1.0",
        sizeBytes: 120 * MB,
        installDate: "2026-12-27",
        uninstallString: `"C:\\Program Files\\${programName}\\uninstall.exe"`,
        quietUninstallString: null,
        installLocation: `C:\\Program Files\\${programName}`,
        displayIcon: `C:\\Program Files\\${programName}\\${programName}.exe`,
      },
    ];
  }
  return {
    profileId: id,
    programName,
    entryCount: 3,
    savedPath: `C:\\Users\\Alex\\AppData\\Local\\Cleanarator\\Traces\\${id}.json`,
  };
}

export async function getProgramIcon(
  _displayIcon: string | null,
): Promise<string | null> {
  // Demonstração sem ícones reais: a UI mostra a inicial do nome.
  return null;
}

// M5.1 — Limpeza por aplicação (dados fictícios; nada real é tocado)

type DemoAppPaths = [string, number, AppRuleRisk, number][];

export async function appCleanup(): Promise<AppCleanupReport> {
  await wait();
  const now = Date.now();
  const day = 86_400_000;
  const roaming = "C:\\Users\\Alex\\AppData\\Roaming";
  const local = "C:\\Users\\Alex\\AppData\\Local";
  const groups: [string, string, DemoAppPaths][] = [
    ["discord", "Discord", [
      [`${roaming}\\discord\\Cache`, 420, "cache", 2],
      [`${roaming}\\discord\\Code Cache`, 96, "cache", 2],
      [`${roaming}\\discord\\GPUCache`, 48, "cache", 1],
    ]],
    ["teams", "Microsoft Teams", [
      [`${roaming}\\Microsoft\\Teams\\Cache`, 310, "cache", 5],
    ]],
    ["slack", "Slack", [
      [`${roaming}\\Slack\\Cache`, 260, "cache", 3],
      [`${roaming}\\Slack\\Code Cache`, 74, "cache", 3],
    ]],
    ["spotify", "Spotify", [
      [`${roaming}\\Spotify\\Storage`, 1240, "review", 7],
    ]],
    ["steam", "Steam", [
      [`${local}\\Steam\\htmlcache`, 180, "cache", 4],
      [`${local}\\Steam\\appcache\\shadercache`, 640, "cache", 12],
    ]],
    ["adobe", "Adobe", [
      [`${roaming}\\Adobe\\Common\\Media Cache`, 2100, "cache", 30],
      [`${roaming}\\Adobe\\Common\\Media Cache Files`, 5400, "cache", 30],
    ]],
    ["vscode", "Visual Studio Code", [
      [`${roaming}\\Code\\Cache`, 150, "cache", 1],
      [`${roaming}\\Code\\CachedData`, 380, "cache", 1],
      [`${roaming}\\Code\\logs`, 64, "review", 1],
    ]],
    ["chrome", "Google Chrome", [
      [`${local}\\Google\\Chrome\\User Data\\Default\\Cache`, 1860, "cache", 1],
      [`${local}\\Google\\Chrome\\User Data\\Default\\Code Cache`, 540, "cache", 1],
      [`${local}\\Google\\Chrome\\User Data\\Default\\GPUCache`, 120, "cache", 1],
      [`${local}\\Google\\Chrome\\User Data\\Profile 1\\Cache`, 420, "cache", 6],
    ]],
    ["firefox", "Mozilla Firefox", [
      [`${local}\\Mozilla\\Firefox\\Profiles\\abc123.default\\cache2\\entries`, 642, "cache", 2],
    ]],
  ];
  const apps = groups.map(([appId, displayName, paths]) => {
    const items = paths
      .map(([path, mb, risk, ageDays]) => {
        item(path, mb); // regista o tamanho para o `remove()` da demo.
        return {
          appId,
          path,
          sizeBytes: mb * MB,
          lastModifiedMs: now - ageDays * day,
          risk,
          requiresClose: true,
          protected: false,
          excluded: isExcludedDemo(path),
        };
      })
      .filter(remaining);
    return {
      appId,
      displayName,
      requiresClose: true,
      items,
      totalBytes: items.reduce((sum, entry) => sum + entry.sizeBytes, 0),
    };
  });
  return {
    apps,
    totalBytes: apps.reduce((sum, app) => sum + app.totalBytes, 0),
  };
}

export async function appProcesses(appId: string): Promise<RunningProcess[]> {
  await wait();
  // Demonstração: Discord e Google Chrome «em execução» para exercitar o
  // aviso «fecha a app antes de limpar».
  if (appId === "discord") {
    return [
      {
        pid: 3120,
        name: "Discord.exe",
        path: "C:\\Users\\Alex\\AppData\\Local\\Discord\\Discord.exe",
      },
    ];
  }
  if (appId === "chrome") {
    return [
      {
        pid: 5480,
        name: "chrome.exe",
        path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      },
      {
        pid: 5481,
        name: "chrome.exe",
        path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      },
    ];
  }
  return [];
}

// M5.2 — Agendamento (demonstração, sem Task Scheduler real)

let demoSchedule: ScheduleProfile = { ...DEMO_SCHEDULE_DEFAULT };
let demoLastReport: AutoReportSummary | null = null;

function demoSummaryFromReport(report: AutoCleanupReport, path: string): AutoReportSummary {
  let deletedCount = 0, recycledCount = 0, protectedCount = 0, failedCount = 0, freedBytes = 0, movedBytes = 0;
  const failures: AutoReportSummary["failures"] = [];
  for (const r of report.results) {
    if (r.status === "deleted") { deletedCount++; freedBytes += r.freedBytes; }
    else if (r.status === "recycled") { recycledCount++; movedBytes += r.sizeBytes; }
    else if (r.status === "protected") protectedCount++;
    else if (r.status === "failed" || r.status === "permissionDenied" || r.status === "inUse") {
      failedCount++;
      if (failures.length < 50) failures.push({ path: r.path, status: r.status, reason: r.reason ?? null, detail: r.detail ?? null });
    }
  }
  return {
    reportId: report.id, reportPath: path, startedAtMs: report.startedAtMs, finishedAtMs: report.finishedAtMs,
    deleteMode: report.deleteMode, categories: report.categories, itemCount: report.itemCount,
    deletedCount, recycledCount, protectedCount, failedCount, freedBytes, movedBytes, failures,
  };
}

export async function getScheduleInfo(): Promise<ScheduleInfo> {
  await wait();
  return {
    profile: { ...demoSchedule },
    taskName: "CleanaratorAutoCleanup",
    taskRegistered: demoSchedule.enabled,
    nextRunAtMs: demoSchedule.enabled ? Date.now() + 3600_000 : null,
    lastReport: demoLastReport,
  };
}

export async function saveSchedule(profile: ScheduleProfile): Promise<ScheduleSaveResult> {
  await wait();
  if (profile.enabled && profile.deleteMode === "recycle" && profile.categories.includes("recycleBin")) {
    return { profile: { ...demoSchedule }, taskRegistered: demoSchedule.enabled, error: "invalidProfile", detail: null };
  }
  demoSchedule = { ...profile, categories: [...profile.categories] };
  return { profile: { ...demoSchedule }, taskRegistered: demoSchedule.enabled, error: null, detail: null };
}

export async function removeSchedule(): Promise<ScheduleRemoveResult> {
  await wait();
  demoSchedule = { ...demoSchedule, enabled: false };
  return { taskRemoved: true, profile: { ...demoSchedule }, error: null, detail: null };
}

export async function runScheduleNow(): Promise<ScheduleRunResult> {
  await wait();
  const started = Date.now();
  const recycled = demoSchedule.deleteMode === "recycle";
  const report: AutoCleanupReport = {
    version: 1,
    id: `demo-${started}`,
    profileId: "default",
    startedAtMs: started,
    finishedAtMs: started + 1200,
    deleteMode: demoSchedule.deleteMode,
    categories: [...demoSchedule.categories],
    itemCount: 2,
    freedBytes: recycled ? 0 : 128 * 1024 * 1024,
    failedCount: 0,
    categoryErrors: [],
    results: [
      { path: "C:\\Users\\Alex\\AppData\\Local\\Temp\\demo.tmp", status: recycled ? "recycled" : "deleted", freedBytes: recycled ? 0 : 128 * 1024 * 1024, sizeBytes: 128 * 1024 * 1024, reason: null, detail: null },
      { path: "C:\\Users\\Alex\\AppData\\Local\\Temp\\keep", status: "protected", freedBytes: 0, sizeBytes: 1024, reason: "excludedByUser", detail: null },
    ],
  };
  demoLastReport = demoSummaryFromReport(report, "C:\\Users\\Alex\\AppData\\Local\\Cleanarator\\Reports\\demo.json");
  return { status: "completed", report };
}
