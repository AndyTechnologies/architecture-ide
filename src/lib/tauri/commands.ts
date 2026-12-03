/**
 * Typed IPC command wrappers.
 * Components MUST NOT import `invoke` or Rust command names directly.
 * All communication goes through this module.
 */

import { invoke } from "@tauri-apps/api/core";
import type {
  StatisticsSummary,
  CalculateStatisticsInput,
  IpcError,
} from "./types";

/**
 * Calls the `calculate_statistics` Tauri command.
 * @param values - Array of numbers to compute statistics for.
 * @returns Promise resolving to StatisticsSummary.
 * @throws IpcError - Wrapped transport or backend errors.
 */
export async function calculateStatistics(
  values: number[],
): Promise<StatisticsSummary> {
  const input: CalculateStatisticsInput = { values };

  try {
    // The backend returns StatisticsSummaryDTO which serializes to camelCase
    // (count, sum, mean, median, min, max, stdDev) via serde(rename_all = "camelCase").
    // args must be Record<string, unknown> | number[] | ArrayBuffer | Uint8Array
    const result = await invoke<StatisticsSummary>(
      "calculate_statistics",
      input as unknown as Record<string, unknown>,
    );
    return result;
  } catch (error) {
    // Backend errors are already serialized as { code, message } via AppError::to_ipc.
    // Transport errors (invoke rejection) are wrapped in a generic IpcError.
    if (isIpcErrorLike(error)) {
      throw error as IpcError;
    }
    throw {
      code: "internal" as const,
      message: error instanceof Error ? error.message : "unknown transport error",
    };
  }
}

/**
 * Type guard for objects that look like IpcError (duck typing for catch clause).
 */
function isIpcErrorLike(error: unknown): error is IpcError {
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    "message" in error &&
    typeof (error as Record<string, unknown>).code === "string" &&
    typeof (error as Record<string, unknown>).message === "string"
  );
}