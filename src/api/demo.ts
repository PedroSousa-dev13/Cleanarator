// Isolated, in-memory dataset for the non-Tauri browser preview only.
import type {
  CategoryReport,
  CleanCategoryId,
  DeleteItemResult,
  DeveloperScanReport,
  DevRootReport,
  DockerReport,
  DevArtifactType,
  DiskReport,
  InstalledProgram,
  Residual,
  ScannedItem,
  UninstallResult,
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
    uninstallString: `"C:\\Program Files\\${name}\\uninstall.exe"`,
    quietUninstallString: null,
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
export async function residuals(name: string): Promise<Residual[]> {
  await wait();
  const entries: Residual[] = [
    {
      ...item(`C:\\Users\\Alex\\AppData\\Local\\${name}`, 164),
      residualType: "localAppDataFolder",
    },
    {
      ...item(`C:\\Program Files\\${name}`, 32),
      residualType: "programFilesFolder",
    },
    {
      ...item(
        `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${name}`,
        0,
      ),
      residualType: "registryUninstallKey",
    },
  ];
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
    locked = false,
  ): CategoryReport {
    const all = files
      .map(([file, mb, count]) => ({
        ...item(base + "\\" + file, mb, count === 1 ? "file" : "directory"),
        count,
        protected: locked,
      }))
      .filter(remaining);
    return {
      id,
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
  const dirs: [DevArtifactType, string, number][] = [
    ["cargoArchives", ".cargo\\registry\\cache", 1380],
    ["cargoSources", ".cargo\\registry\\src", 3410],
    ["npmCache", "AppData\\Local\\npm-cache\\_cacache", 1720],
    ["pnpmStore", "AppData\\Local\\pnpm\\store", 812],
    ["pipCache", "AppData\\Local\\pip\\Cache", 560],
    ["gradleCache", ".gradle\\caches", 2230],
    ["nugetCache", "AppData\\Local\\NuGet\\v3-cache", 302],
  ];
  return dirs
    .map(([artifactType, suffix, size]) => {
      const path = "C:\\Users\\Demo\\" + suffix;
      return {
        path,
        error: null,
        artifacts: [
          {
            ...item(path, size),
            artifactType,
            protected: false,
            removal: { code: "filesystem" as const },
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
    danglingImages: [
      {
        ...item("sha256:demo-api", 610),
        artifactType: "dockerImage" as const,
        protected: false,
        removal: { code: "dockerImage" as const },
      },
    ].filter(remaining),
    unusedVolumes: [
      {
        ...item("base-dados-local", 345),
        artifactType: "dockerVolume",
        protected: false,
        removal: { code: "notRemovable", reason: "manualConfirmation" },
      },
    ],
  };
}

export async function developer(roots: string[]): Promise<DeveloperScanReport> {
  await wait();
  return {
    roots: roots.map((path) => ({
      path,
      error: null,
      artifacts: (
        [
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
        ] as const
      )
        .filter(remaining)
        .map((a) => ({
          ...a,
          protected: false,
          removal: { code: "filesystem" },
        })),
    })),
    docker: null,
  };
}
export async function remove(paths: string[]): Promise<DeleteItemResult[]> {
  await wait();
  return paths.map((path) => {
    const freedBytes = sizes.get(path) ?? 0;
    removed.add(path);
    freed += freedBytes;
    return { path, freedBytes, status: "deleted" };
  });
}
export const capacity = () => ({
  root: "C:\\",
  totalBytes: 512 * GB,
  freeBytes: 164 * GB + freed,
});
export async function disk(path: string): Promise<DiskReport> {
  await wait();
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
    ["Steam\\Games.pak", "Adobe\\assets.dat", "Microsoft\\Office.bin"],
    ["System32\\system.dat", "Installer\\update.msi"],
    ["Packages\\data.bin", "Cache\\cache.bin"],
    ["Common Files\\data.bin", "Apps\\assets.pak"],
    ["app\\target\\build.lib", "web\\public\\video.mp4"],
    ["2025.zip", "2024.zip"],
  ];
  const totals = [
    146 * GB - freed,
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
    })),
  );
  const prefix = path.endsWith("\\") ? path : path + "\\";
  const largest = files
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
  return {
    items: [...children.values()].sort((a, b) => b.sizeBytes - a.sizeBytes),
    largest,
    totalBytes: largest.reduce((a, b) => a + b.sizeBytes, 0),
    fileCount: largest.length,
    skipped: 0,
    omitted: 0,
  };
}
