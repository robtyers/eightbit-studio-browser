/** Transport bounds mirror the authoritative original-machine session contract. */
export const MONITOR_CASSETTE_LIMIT = 1024 * 1024;
export const MONITOR_REQUEST_LIMIT = 21024 * 1024;
export const MONITOR_RESPONSE_LIMIT = MONITOR_CASSETTE_LIMIT * 4 + 1024 * 1024;
export const BBC_SSD_BYTES = 204_800;
export type BbcDiscExport = { operation: "bbc-disc-extract"; sha256: string; index: number } | { operation: "bbc-disc-export"; sha256: string };
export type BbcDiscCommand = { operation: "bbc-disc-catalogue" } | { operation: "bbc-disc-copy"; sha256: string } | { operation: "bbc-disc-mount"; bytes: number[] } | BbcDiscExport;
export type MonitorCommand = { operation: "advance"; cycles: number } | { operation: "state" | "reset" | "stop" | "release" | "release-keys" | "rewind-cassette" | "eject-cassette" | "start-recording" | "finish-recording" | "discard-recording" | "export-recording" } | { operation: "type"; text: string } | { operation: "key"; code: string; pressed: boolean } | { operation: "mount-cassette" | "mount-wav"; bytes: number[] } | BbcDiscCommand;
export type MonitorTransport = (command: MonitorCommand) => Promise<unknown>;
