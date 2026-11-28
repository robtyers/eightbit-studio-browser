import { useEffect, useRef, useState } from "react";
import { BBC_SSD_BYTES, type BbcDiscCommand, type BbcDiscExport, type MonitorTransport } from "../services/monitorProtocol";

interface DiscEntry { index: number; name: string; directory: string; locked: boolean; length: number }
interface DiscCatalogue { sha256: string; title: string; working: boolean; entries: DiscEntry[] }
type SaveDisc = (selection: BbcDiscExport) => Promise<"saved" | "cancelled">;
const printable = /^[ -~]*$/;

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function owner(value: unknown, sessionId: number): Record<string, unknown> {
  if (!record(value) || value.schemaVersion !== 1 || value.sessionId !== sessionId) throw new Error("BBC disc session changed.");
  return value;
}

function catalogue(value: unknown, sessionId: number): DiscCatalogue {
  const reply = owner(value, sessionId);
  const data = reply.catalogue;
  if (reply.kind !== "catalogue" || typeof reply.working !== "boolean" || !record(data) || data.schemaVersion !== 1
    || typeof data.sha256 !== "string" || !/^[a-f0-9]{64}$/.test(data.sha256)
    || typeof data.title !== "string" || data.title.length > 12 || !printable.test(data.title)
    || !Array.isArray(data.entries) || data.entries.length > 31) throw new Error("Invalid BBC disc catalogue.");
  const entries = data.entries.map((entry: unknown, index): DiscEntry => {
    if (!record(entry) || entry.index !== index || typeof entry.name !== "string" || entry.name.length < 1 || entry.name.length > 7
      || !printable.test(entry.name) || typeof entry.directory !== "string" || !/^[!-~]$/.test(entry.directory)
      || typeof entry.locked !== "boolean" || typeof entry.length !== "number" || !Number.isInteger(entry.length)
      || entry.length < 0 || entry.length > BBC_SSD_BYTES) throw new Error("Invalid BBC disc catalogue entry.");
    return { index, name: entry.name, directory: entry.directory, locked: entry.locked, length: entry.length };
  });
  return { sha256: data.sha256, title: data.title, working: reply.working, entries };
}

function download(value: unknown, sessionId: number) {
  const reply = owner(value, sessionId);
  const { filename, bytes } = reply;
  if (reply.kind !== "download" || typeof filename !== "string" || !/^(bbc-working\.ssd|bbc-file-[0-9]{2}\.bin)$/.test(filename)
    || !Array.isArray(bytes) || bytes.length > BBC_SSD_BYTES || (filename.endsWith(".ssd") && bytes.length !== BBC_SSD_BYTES)
    || !bytes.every((byte: unknown) => typeof byte === "number" && Number.isInteger(byte) && byte >= 0 && byte <= 255)) {
    throw new Error("Invalid BBC disc export.");
  }
  const url = URL.createObjectURL(new Blob([Uint8Array.from(bytes)], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  // Safari can read the URL after the click-dispatch turn has completed.
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

/** Disc actions are explicit and use separate replies from display frames. */
export function BbcDiscPanel({ sessionId, request, save, disabled, active, readOnly = false }: { sessionId: number; request: MonitorTransport; save?: SaveDisc; disabled: boolean; active?: () => boolean; readOnly?: boolean }) {
  const [disc, setDisc] = useState<DiscCatalogue>();
  const [selected, setSelected] = useState(0);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const lifetime = useRef(0);
  const enabled = useRef(!disabled);
  enabled.current = !disabled;
  useEffect(() => () => { lifetime.current += 1; }, [request, sessionId]);

  async function perform(action: (current: () => boolean) => Promise<void>) {
    if (pending.current || disabled) return;
    pending.current = true;
    const owner = lifetime.current;
    const current = () => owner === lifetime.current && enabled.current && (active?.() ?? true);
    setBusy(true);
    setMessage("");
    try { await action(current); }
    catch (error) { if (current()) setMessage(error instanceof Error ? error.message : "BBC disc operation failed."); }
    finally { pending.current = false; if (owner === lifetime.current) setBusy(false); }
  }

  async function inspect(command: BbcDiscCommand, current: () => boolean) {
    const next = catalogue(await request(command), sessionId);
    if (current()) { setDisc(next); setSelected(0); }
  }

  function mount(file: File) {
    void perform(async current => {
      if (file.size !== BBC_SSD_BYTES || !file.name.toLowerCase().endsWith(".ssd")) throw new Error("Choose an 80-track, 200 KiB single-sided SSD.");
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (bytes.length !== BBC_SSD_BYTES) throw new Error("The BBC disc size changed while reading it.");
      if (current()) await inspect({ operation: "bbc-disc-mount", bytes: Array.from(bytes) }, current);
    });
  }

  function saveFile(selection: BbcDiscExport) {
    void perform(async current => {
      if (save) {
        const status = await save(selection);
        if (current() && status === "saved") setMessage("Saved a new BBC disc file.");
      } else {
        const reply = await request(selection);
        if (current()) download(reply, sessionId);
      }
    });
  }

  return <details>
    <summary>DFS disc</summary>
    <fieldset disabled={disabled || busy}>
      <legend>Disc contents</legend>
      <button type="button" onClick={() => void perform(current => inspect({ operation: "bbc-disc-catalogue" }, current))}>Read catalogue</button>{" "}
      {!readOnly && <label>Open SSD as working copy <input type="file" accept=".ssd,application/octet-stream" onChange={event => {
        const file = event.currentTarget.files?.[0];
        event.currentTarget.value = "";
        if (file) mount(file);
      }} /></label>}
      {disc && <>
        <p>{disc.title || "Untitled disc"} · {disc.working ? "Working copy" : "Read-only"}</p>
        {!readOnly && !disc.working && <button type="button" onClick={() => void perform(current => inspect({ operation: "bbc-disc-copy", sha256: disc.sha256 }, current))}>Use writable copy</button>}
        {disc.entries.length > 0 && <div>
          <label>DFS file <select value={selected} onChange={event => setSelected(Number(event.currentTarget.value))}>
            {disc.entries.map(entry => <option key={entry.index} value={entry.index}>{entry.directory}.{entry.name} · {entry.length} bytes{entry.locked ? " · locked" : ""}</option>)}
          </select></label>{" "}
          <button type="button" onClick={() => saveFile({ operation: "bbc-disc-extract", sha256: disc.sha256, index: selected })}>Extract file…</button>
        </div>}
        {!readOnly && disc.working && <button type="button" onClick={() => saveFile({ operation: "bbc-disc-export", sha256: disc.sha256 })}>Save working SSD…</button>}
      </>}
    </fieldset>
    <p role="status">{message}</p>
  </details>;
}
