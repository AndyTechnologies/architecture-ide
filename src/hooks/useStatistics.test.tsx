/**
 * Tests for useStatistics hook.
 * Mocks the calculateStatistics command and tests hook lifecycle.
 */

import { vi, describe, it, expect, beforeEach, Mock } from "vitest";
import { renderHook, act, waitFor } from "@testing-library/react";
import { useStatistics } from "./useStatistics";
import type { StatisticsSummary, IpcError } from "../lib/tauri/types";

// Mock the commands module
vi.mock("../lib/tauri/commands", () => ({
  calculateStatistics: vi.fn(),
}));

import { calculateStatistics } from "../lib/tauri/commands";

const mockCalculateStatistics = calculateStatistics as Mock;

describe("useStatistics", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  const createMockResult = (overrides: Partial<StatisticsSummary> = {}): StatisticsSummary => ({
    count: 3,
    sum: 6,
    mean: 2,
    median: 2,
    min: 1,
    max: 3,
    stdDev: Math.sqrt(2 / 3),
    ...overrides,
  });

  it("starts with loading=true, data=null, error=null", () => {
    mockCalculateStatistics.mockResolvedValue(createMockResult());

    const { result } = renderHook(() => useStatistics([1, 2, 3]));

    expect(result.current.loading).toBe(true);
    expect(result.current.data).toBeNull();
    expect(result.current.error).toBeNull();
  });

  it("sets data on success and loading=false", async () => {
    const mockResult = createMockResult({ count: 5, sum: 15, mean: 3 });
    mockCalculateStatistics.mockResolvedValue(mockResult);

    const { result } = renderHook(() => useStatistics([1, 2, 3, 4, 5]));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.data).toEqual(mockResult);
    expect(result.current.error).toBeNull();
  });

  it("sets error on failure and loading=false", async () => {
    const ipcError: IpcError = {
      code: "empty_input",
      message: "empty input",
    };
    mockCalculateStatistics.mockRejectedValue(ipcError);

    const { result } = renderHook(() => useStatistics([]));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.data).toBeNull();
    expect(result.current.error).toEqual(ipcError);
  });

  it("wraps unknown errors into internal IpcError", async () => {
    mockCalculateStatistics.mockRejectedValue(new Error("transport failed"));

    const { result } = renderHook(() => useStatistics([1, 2, 3]));

    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.data).toBeNull();
    expect(result.current.error).toMatchObject({
      code: "internal",
      message: "transport failed",
    });
  });

  it("refetch re-triggers calculation with current values", async () => {
    const firstResult = createMockResult({ count: 2, sum: 3 });
    const secondResult = createMockResult({ count: 3, sum: 6 });
    mockCalculateStatistics
      .mockResolvedValueOnce(firstResult)
      .mockResolvedValueOnce(secondResult);

    const { result } = renderHook(() => useStatistics([1, 2]));

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.data).toEqual(firstResult);

    // Refetch with same values
    await act(async () => {
      await result.current.refetch();
    });

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.data).toEqual(secondResult);
    expect(mockCalculateStatistics).toHaveBeenCalledTimes(2);
  });

  it("refetch uses latest values (via ref)", async () => {
    const firstResult = createMockResult({ count: 2 });
    const secondResult = createMockResult({ count: 3 });
    mockCalculateStatistics
      .mockResolvedValueOnce(firstResult)
      .mockResolvedValueOnce(secondResult);

    const { result, rerender } = renderHook(
      ({ values }) => useStatistics(values),
      { initialProps: { values: [1, 2] } },
    );

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.data).toEqual(firstResult);

    // Update values and refetch
    rerender({ values: [1, 2, 3] });
    await act(async () => {
      await result.current.refetch();
    });

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.data).toEqual(secondResult);
    // Last call should have been with new values
    expect(mockCalculateStatistics).toHaveBeenLastCalledWith([1, 2, 3]);
  });

  it("clears previous error on refetch", async () => {
    const ipcError: IpcError = {
      code: "non_finite_value",
      message: "non finite value at index 1",
    };
    const successResult = createMockResult();
    mockCalculateStatistics
      .mockRejectedValueOnce(ipcError)
      .mockResolvedValueOnce(successResult);

    const { result } = renderHook(() => useStatistics([1, NaN]));

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.error).toEqual(ipcError);

    // Refetch with valid values
    await act(async () => {
      await result.current.refetch();
    });

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.error).toBeNull();
    expect(result.current.data).toEqual(successResult);
  });

  it("refetch can be called multiple times sequentially", async () => {
    const results = [
      createMockResult({ count: 1 }),
      createMockResult({ count: 2 }),
      createMockResult({ count: 3 }),
    ];
    mockCalculateStatistics
      .mockResolvedValueOnce(results[0])
      .mockResolvedValueOnce(results[1])
      .mockResolvedValueOnce(results[2]);

    const { result } = renderHook(() => useStatistics([1]));

    await waitFor(() => expect(result.current.loading).toBe(false));

    // Call refetch multiple times sequentially
    await act(async () => {
      await result.current.refetch();
    });
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.data).toEqual(results[1]);

    await act(async () => {
      await result.current.refetch();
    });
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.data).toEqual(results[2]);
  });
});