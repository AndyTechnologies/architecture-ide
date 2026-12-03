/**
 * Tests for Tauri command wrappers.
 * Mocks `invoke` to verify correct argument passing and response mapping.
 */

import { vi, describe, it, expect, beforeEach, Mock } from "vitest";
import { calculateStatistics } from "./commands";
import type { StatisticsSummary, IpcError } from "./types";

// Mock @tauri-apps/api/core
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";

const mockInvoke = invoke as Mock;

describe("calculateStatistics", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("calls invoke with correct command name and arguments", async () => {
    const mockResult: StatisticsSummary = {
      count: 3,
      sum: 6,
      mean: 2,
      median: 2,
      min: 1,
      max: 3,
      stdDev: 0.816496580927726,
    };
    mockInvoke.mockResolvedValue(mockResult);

    const result = await calculateStatistics([1, 2, 3]);

    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("calculate_statistics", {
      values: [1, 2, 3],
    });
    expect(result).toEqual(mockResult);
  });

  it("returns mapped StatisticsSummary on success", async () => {
    const mockResult: StatisticsSummary = {
      count: 5,
      sum: 15,
      mean: 3,
      median: 3,
      min: 1,
      max: 5,
      stdDev: Math.sqrt(2),
    };
    mockInvoke.mockResolvedValue(mockResult);

    const result = await calculateStatistics([1, 2, 3, 4, 5]);

    expect(result.count).toBe(5);
    expect(result.sum).toBe(15);
    expect(result.mean).toBe(3);
    expect(result.median).toBe(3);
    expect(result.min).toBe(1);
    expect(result.max).toBe(5);
    expect(result.stdDev).toBeCloseTo(Math.sqrt(2));
  });

  it("throws IpcError when invoke rejects with backend error shape", async () => {
    const backendError: IpcError = {
      code: "empty_input",
      message: "empty input",
    };
    mockInvoke.mockRejectedValue(backendError);

    await expect(calculateStatistics([])).rejects.toEqual(backendError);
  });

  it("wraps non-IpcError rejections into generic internal IpcError", async () => {
    mockInvoke.mockRejectedValue(new Error("network failure"));

    await expect(calculateStatistics([1, 2, 3])).rejects.toMatchObject({
      code: "internal",
      message: "network failure",
    });
  });

  it("wraps unknown rejection values into generic internal IpcError", async () => {
    mockInvoke.mockRejectedValue("string error");

    await expect(calculateStatistics([1, 2, 3])).rejects.toMatchObject({
      code: "internal",
      message: "unknown transport error",
    });
  });

  it("passes empty array correctly", async () => {
    const backendError: IpcError = {
      code: "empty_input",
      message: "empty input",
    };
    mockInvoke.mockRejectedValue(backendError);

    await expect(calculateStatistics([])).rejects.toMatchObject({
      code: "empty_input",
    });
    expect(mockInvoke).toHaveBeenCalledWith("calculate_statistics", {
      values: [],
    });
  });
});