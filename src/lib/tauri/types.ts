/**
 * TypeScript types for the Tauri IPC contract.
 * Matches the Rust DTOs exactly: `StatisticsSummaryDTO` in
 * apps/desktop/src-tauri/src/legacy_statistics.rs and `AppErrorIpc` in
 * crates/architecture-infrastructure/src/error.rs.
 * No `any` used — all types are explicit.
 */

/// Statistics summary returned by `calculate_statistics` command.
/// Corresponds to `StatisticsSummaryDTO` with serde(rename_all = "camelCase").
export interface StatisticsSummary {
  count: number;
  sum: number;
  mean: number;
  median: number;
  min: number;
  max: number;
  stdDev: number;
}

/// IPC error shape serialized from Rust `AppError`.
/// Tagged by `code`, with human-readable `message`.
export interface IpcError {
  code:
    | "empty_input"
    | "non_finite_value"
    | "too_many_values"
    | "internal";
  message: string;
}

/// Type guard to check if a value is an IpcError.
export function isIpcError(value: unknown): value is IpcError {
  return (
    typeof value === "object" &&
    value !== null &&
    "code" in value &&
    "message" in value &&
    typeof (value as Record<string, unknown>).code === "string" &&
    typeof (value as Record<string, unknown>).message === "string"
  );
}

/// Input type for the calculate_statistics command.
export interface CalculateStatisticsInput {
  values: number[];
}