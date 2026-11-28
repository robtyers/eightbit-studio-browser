import type { MachinePanelStatus } from "@eightbitstudio/workbench/components/MachineDebugPanel";
import { record } from "./contracts";

export interface BbcDebuggerPort {
  command(operation: "step" | "continue" | "pause", stopId: number): Promise<unknown>;
}

export interface BbcInspection extends MachinePanelStatus {
  stopId: number;
  sourceLine: number | null;
  basicLine: number | null;
}

function integer(value: unknown, max: number): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 && value <= max;
}

export function bbcInspection(value: unknown, sessionId: number, revision: string, kind: "assembly" | "basic"): BbcInspection {
  if (!record(value) || value.schemaVersion !== 1 || value.sessionId !== sessionId || value.revision !== revision || value.kind !== kind
    || (value.state !== "running" && value.state !== "stopped" && value.state !== "failed" && value.state !== "terminated")
    || typeof value.message !== "string" || value.message.length > 256 || !integer(value.stopId, 0xffffffff)
    || typeof value.valuesValid !== "boolean" || typeof value.breakpointVerified !== "boolean" || !integer(value.breakpointAddress, 65535)
    || (value.sourceLine !== null && (!integer(value.sourceLine, 128 * 1024) || value.sourceLine === 0))
    || (value.basicLine !== null && (kind !== "basic" || !integer(value.basicLine, 32767)))
    || !integer(value.cycles, Number.MAX_SAFE_INTEGER)) throw new Error("Invalid BBC debugger inspection.");

  let registers: Record<string, number> | null = null;
  if (value.registers !== null) {
    const actual = value.registers;
    const names = ["a", "x", "y", "p", "sp", "pc"];
    if (!record(actual) || Object.keys(actual).length !== names.length) throw new Error("Invalid BBC registers.");
    registers = {};
    for (const name of names) {
      const register = actual[name];
      if (!integer(register, name === "pc" ? 65535 : 255)) throw new Error("Invalid BBC register value.");
      registers[name] = register;
    }
  }
  let memory: BbcInspection["memory"] = null;
  if (value.memory !== null) {
    const data = value.memory;
    if (!record(data) || !integer(data.startAddress, 32767) || !Array.isArray(data.bytes) || !data.bytes.length
      || data.bytes.length > 64 || data.startAddress + data.bytes.length > 32768
      || !data.bytes.every(byte => integer(byte, 255))) throw new Error("Invalid BBC memory inspection.");
    memory = { startAddress: data.startAddress, bytes: data.bytes };
  }
  if (value.state === "stopped" ? !value.valuesValid || !registers || !value.stopId
    : value.valuesValid || value.breakpointVerified || registers || memory || value.sourceLine !== null || value.basicLine !== null) {
    throw new Error("Stale BBC debugger values.");
  }
  return {
    state: value.state, message: value.message, stopId: value.stopId, valuesValid: value.valuesValid,
    breakpointAddress: value.breakpointAddress, breakpointVerified: value.breakpointVerified,
    sourceLine: value.sourceLine, basicLine: value.basicLine, registers, memory, disassembly: [],
  };
}
