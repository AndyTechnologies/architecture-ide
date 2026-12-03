/**
 * React hook for statistics computation via Tauri IPC.
 * Encapsulates loading, error, and data state.
 * No external dependencies (no TanStack Query, no Zustand).
 */

import { useState, useCallback, useEffect, useRef, useLayoutEffect } from "react";
import { calculateStatistics } from "../lib/tauri/commands";
import type { StatisticsSummary, IpcError } from "../lib/tauri/types";

interface UseStatisticsResult {
  data: StatisticsSummary | null;
  loading: boolean;
  error: IpcError | null;
  refetch: () => Promise<void>;
}

/**
 * Hook to compute statistics for a given array of values.
 * @param values - Array of numbers to compute statistics for.
 * @returns Object with data, loading, error, and refetch function.
 *
 * Lifecycle:
 * - Initial: loading=true, data=null, error=null
 * - Success: loading=false, data=StatisticsSummary, error=null
 * - Error: loading=false, data=null, error=IpcError
 * - refetch() re-triggers the computation with current values.
 */
export function useStatistics(values: number[]): UseStatisticsResult {
  const [data, setData] = useState<StatisticsSummary | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<IpcError | null>(null);

  const valuesRef = useRef(values);
  // Update ref in layout effect to avoid "Cannot update ref during render" error
  useLayoutEffect(() => {
    valuesRef.current = values;
  }, [values]);

  const fetch = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await calculateStatistics(valuesRef.current);
      setData(result);
    } catch (err) {
      setData(null);
      if (err && typeof err === "object" && "code" in err && "message" in err) {
        setError(err as IpcError);
      } else {
        setError({
          code: "internal",
          message: err instanceof Error ? err.message : "unknown error",
        });
      }
    } finally {
      setLoading(false);
    }
  }, []);

  // Initial fetch on mount - standard data-fetching pattern.
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect
    fetch();
  }, [fetch]);

  return { data, loading, error, refetch: fetch };
}