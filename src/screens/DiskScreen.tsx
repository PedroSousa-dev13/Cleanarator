import { useState, useEffect, useRef } from "react";
import {
  FolderOpen,
  HardDrive,
  Folder,
  File,
  ChevronRight,
  RefreshCw,
} from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Screen } from "../components/Screen";
import {
  analyzeDisk,
  cancelDiskScan,
  isDemo,
  type DiskReport,
  type ScannedItem,
} from "../api";
import { useWorkspace } from "../state/workspace";
import { useCurrentView } from "../state/useCurrentView";
import { formatSize, formatCount } from "../lib/format";

const name = (item: ScannedItem) => item.path.split("\\").pop();
const colors = [
  "#51e6bb",
  "#83adff",
  "#b59aff",
  "#ffbd87",
  "#ff95b8",
  "#66dcee",
  "#e9dc75",
];
function tiles(
  items: ScannedItem[],
  x = 0,
  y = 0,
  w = 100,
  h = 100,
): {
  item: ScannedItem;
  left: string;
  top: string;
  width: string;
  height: string;
}[] {
  if (!items.length) return [];
  if (items.length === 1)
    return [
      {
        item: items[0],
        left: x + "%",
        top: y + "%",
        width: w + "%",
        height: h + "%",
      },
    ];
  const total = items.reduce((a, x) => a + x.sizeBytes, 0);
  let index = 1,
    sum = items[0].sizeBytes;
  while (
    index < items.length - 1 &&
    sum + items[index].sizeBytes / 2 < total / 2
  )
    sum += items[index++].sizeBytes;
  const p = sum / total;
  const first = items.slice(0, index),
    second = items.slice(index);
  return w * 2.6 > h
    ? [
        ...tiles(first, x, y, w * p, h),
        ...tiles(second, x + w * p, y, w * (1 - p), h),
      ]
    : [
        ...tiles(first, x, y, w, h * p),
        ...tiles(second, x, y + h * p, w, h * (1 - p)),
      ];
}
export function DiskScreen() {
  const disk = useWorkspace((s) => s.disk);
  const navigate = useCurrentView((s) => s.setCurrent);
  const [report, setReport] = useState<DiskReport>();
  const [trail, setTrail] = useState<string[]>([]);
  const [loading, setLoading] = useState("");
  const [error, setError] = useState("");
  const [files, setFiles] = useState(false);
  const [selected, setSelected] = useState("");
  const seq = useRef(0);
  async function scan(paths: string[]) {
    const path = paths[paths.length - 1];
    const id = ++seq.current;
    setLoading(path);
    setError("");
    try {
      const result = await analyzeDisk(path);
      if (seq.current === id) {
        setReport(result);
        setTrail(paths);
        setFiles(false);
        setSelected("");
      }
    } catch {
      if (seq.current === id)
        setError(
          "Não foi possível analisar esta pasta. Verifica as permissões.",
        );
    } finally {
      if (seq.current === id) setLoading("");
    }
  }
  function cancel() {
    seq.current++;
    void cancelDiskScan().catch(() =>
      setError("Não foi possível interromper a análise."),
    );
    setLoading("");
  }
  useEffect(() => {
    if (isDemo) void scan(["C:\\"]);
    return () => {
      seq.current++;
      void cancelDiskScan();
    };
  }, []);
  async function choose() {
    try {
      const path = isDemo ? "C:\\Users" : await open({ directory: true });
      if (path) void scan([path]);
    } catch {
      setError("Não foi possível abrir o seletor de pastas.");
    }
  }
  function explore(item: ScannedItem) {
    if (item.kind === "directory") void scan([...trail, item.path]);
    else setSelected(item.path);
  }
  const list = (files ? report?.largest : report?.items) ?? [];
  return (
    <Screen id="disco">
      <div className="actions">
        <button
          className="btn primary"
          disabled={!!loading || !disk}
          onClick={() => disk && scan([disk.root])}
        >
          <HardDrive />
          Analisar disco {disk?.root.slice(0, 2)}
        </button>
        <button className="btn" disabled={!!loading} onClick={choose}>
          <FolderOpen />
          Escolher pasta
        </button>
        <button className="text" onClick={() => navigate("sistema")}>
          Rever limpeza <ChevronRight />
        </button>
      </div>
      {error && (
        <p role="alert" className="fail">
          {error}
        </p>
      )}
      {loading ? (
        <div className="panel between">
          <p role="status">
            <RefreshCw className="spin" /> A analisar {loading}
          </p>
          <button className="btn" onClick={cancel}>
            Cancelar
          </button>
        </div>
      ) : !report ? (
        <p className="panel">
          Escolhe o disco do sistema ou uma pasta para criar o mapa de
          utilização. A análise é só de leitura.
        </p>
      ) : (
        <>
          <div className="actions trail">
            {trail.map((path, i) => (
              <button
                key={path}
                className="text"
                onClick={() => scan(trail.slice(0, i + 1))}
              >
                {i ? path.split("\\").pop() : path}
                <ChevronRight />
              </button>
            ))}
            <span>
              {formatSize(report.totalBytes)} · {formatCount(report.fileCount)}{" "}
              ficheiros
            </span>
          </div>
          {!!(report.skipped || report.omitted) && (
            <p className="dim">
              {report.skipped} entradas inacessíveis ou ligações ignoradas ·{" "}
              {report.omitted} itens menores omitidos da lista.
            </p>
          )}
          <div className="actions">
            {["Conteúdo da pasta", "Maiores ficheiros"].map((label, i) => (
              <button
                className="btn"
                key={label}
                aria-pressed={files === !!i}
                onClick={() => {
                  setFiles(!!i);
                  setSelected("");
                }}
              >
                {label}
              </button>
            ))}
          </div>
          {list.length === 0 ? (
            <p className="panel">Sem itens visíveis nesta pasta.</p>
          ) : (
            <>
              {list[0].sizeBytes > 0 && (
                <div className="treemap">
                  {tiles(list.slice(0, 32).filter((x) => x.sizeBytes)).map(
                    ({ item, ...style }, i) => (
                      <button
                        key={item.path}
                        title={item.path + " · " + formatSize(item.sizeBytes)}
                        style={{
                          ...style,
                          background: colors[i % colors.length],
                        }}
                        onClick={() => explore(item)}
                      >
                        <b>{name(item)}</b> {formatSize(item.sizeBytes)}
                      </button>
                    ),
                  )}
                </div>
              )}
              {selected && (
                <div className="panel between">
                  <span className="path">{selected}</span>
                  {!isDemo && (
                    <button
                      className="btn"
                      onClick={() =>
                        revealItemInDir(selected).catch(() =>
                          setError("Não foi possível abrir o Explorador."),
                        )
                      }
                    >
                      Mostrar no Explorador
                    </button>
                  )}
                </div>
              )}
              <div className="panel rows">
                {list.map((item) => (
                  <button
                    className="disk-row"
                    key={item.path}
                    onClick={() => explore(item)}
                  >
                    {item.kind === "file" ? <File /> : <Folder />}
                    <span>{files ? item.path : name(item)}</span>
                    <meter
                      value={item.sizeBytes}
                      max={report.totalBytes || 1}
                    />
                    {formatSize(item.sizeBytes)}
                    <ChevronRight />
                  </button>
                ))}
              </div>
            </>
          )}
        </>
      )}
    </Screen>
  );
}
