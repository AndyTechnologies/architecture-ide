/**
 * Integration tests for StatisticsDemo component.
 * Mocks useStatistics hook and verifies UI states.
 */

import { vi, describe, it, expect, beforeEach, Mock } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { StatisticsDemo } from "./StatisticsDemo";
import type { StatisticsSummary, IpcError } from "../../lib/tauri/types";

// Mock the useStatistics hook
vi.mock("../../hooks/useStatistics", () => ({
  useStatistics: vi.fn(),
}));

import { useStatistics } from "../../hooks/useStatistics";

const mockUseStatistics = useStatistics as Mock;

const createMockResult = (overrides: Partial<StatisticsSummary> = {}): StatisticsSummary => ({
  count: 5,
  sum: 15,
  mean: 3,
  median: 3,
  min: 1,
  max: 5,
  stdDev: Math.sqrt(2),
  ...overrides,
});

describe("StatisticsDemo", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockUseStatistics.mockReturnValue({
      data: null,
      loading: false,
      error: null,
      refetch: vi.fn(),
    });
  });

  it("renders input textarea and calculate button", () => {
    render(<StatisticsDemo />);

    expect(screen.getByLabelText("Numbers (comma-separated)")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /calcular/i })).toBeInTheDocument();
  });

  it("shows empty state initially", () => {
    render(<StatisticsDemo />);

    expect(screen.getByText(/presiona "calcular"/i)).toBeInTheDocument();
  });

  it("shows loading state when loading=true", () => {
    mockUseStatistics.mockReturnValue({
      data: null,
      loading: true,
      error: null,
      refetch: vi.fn(),
    });

    render(<StatisticsDemo />);

    // Button text is "Calculating..." when loading
    expect(screen.getByRole("button", { name: /calculating/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /calculating/i })).toBeDisabled();
  });

  it("displays results table when data is present", () => {
    const mockData = createMockResult();
    mockUseStatistics.mockReturnValue({
      data: mockData,
      loading: false,
      error: null,
      refetch: vi.fn(),
    });

    render(<StatisticsDemo />);

    expect(screen.getByText("Resultados")).toBeInTheDocument();
    expect(screen.getByText("Count")).toBeInTheDocument();
    // Use the table to find the count value (first row, second cell)
    const table = screen.getByRole("table");
    const rows = within(table).getAllByRole("row");
    // First data row (index 1, since index 0 is header)
    const countRow = rows[1];
    expect(within(countRow).getByText("5")).toBeInTheDocument(); // count value
    expect(screen.getByText("Sum")).toBeInTheDocument();
    const sumRow = rows[2];
    expect(within(sumRow).getByText("15")).toBeInTheDocument(); // sum value
    expect(screen.getByText("Mean")).toBeInTheDocument();
    const meanRow = rows[3];
    expect(within(meanRow).getByText("3")).toBeInTheDocument(); // mean value
    expect(screen.getByText("Std Dev (pop.)")).toBeInTheDocument();
  });

  it("displays error section when error is present", () => {
    const mockError: IpcError = {
      code: "empty_input",
      message: "empty input",
    };
    mockUseStatistics.mockReturnValue({
      data: null,
      loading: false,
      error: mockError,
      refetch: vi.fn(),
    });

    render(<StatisticsDemo />);

    expect(screen.getByText("Error")).toBeInTheDocument();
    // Text is split across elements, check within error section
    const errorSection = screen.getByText("Error").closest("section");
    expect(within(errorSection!).getByText(/código:/i)).toBeInTheDocument();
    expect(within(errorSection!).getByText("empty_input")).toBeInTheDocument();
    expect(within(errorSection!).getByText(/mensaje:/i)).toBeInTheDocument();
    // Use regex to match "empty input" which might be split
    expect(within(errorSection!).getByText(/empty input/i)).toBeInTheDocument();
  });

  it("calls refetch when calculate button is clicked", () => {
    const mockRefetch = vi.fn();
    mockUseStatistics.mockReturnValue({
      data: null,
      loading: false,
      error: null,
      refetch: mockRefetch,
    });

    render(<StatisticsDemo />);

    fireEvent.click(screen.getByRole("button", { name: /calcular/i }));

    expect(mockRefetch).toHaveBeenCalledTimes(1);
  });

  it("updates input value on change", () => {
    render(<StatisticsDemo />);

    const textarea = screen.getByLabelText("Numbers (comma-separated)");
    fireEvent.change(textarea, { target: { value: "10, 20, 30" } });

    expect(textarea).toHaveValue("10, 20, 30");
  });

  it("test buttons set predefined inputs", () => {
    render(<StatisticsDemo />);

    // Click empty_input test button
    fireEvent.click(screen.getByRole("button", { name: /empty_input/i }));

    expect(screen.getByLabelText("Numbers (comma-separated)")).toHaveValue("");

    // Click non_finite_value test button
    fireEvent.click(screen.getByRole("button", { name: /non_finite_value/i }));

    expect(screen.getByLabelText("Numbers (comma-separated)")).toHaveValue("1, NaN, 3");

    // Click valid test button
    fireEvent.click(screen.getByRole("button", { name: /caso v.lido/i }));

    expect(screen.getByLabelText("Numbers (comma-separated)")).toHaveValue("1, 2, 3, 4, 5");
  });

  it("shows note for too_many_values test", () => {
    render(<StatisticsDemo />);

    fireEvent.click(screen.getByRole("button", { name: /too_many_values/i }));

    // The note is in a <p> element, not the textarea
    const note = screen.getByText(/too many values test skipped/i, { selector: "p" });
    expect(note).toBeInTheDocument();
  });

  it("highlights active test button", () => {
    render(<StatisticsDemo />);

    const validBtn = screen.getByRole("button", { name: /caso v.lido/i });
    const emptyBtn = screen.getByRole("button", { name: /empty_input/i });

    expect(validBtn).toHaveClass("active");
    expect(emptyBtn).not.toHaveClass("active");

    fireEvent.click(emptyBtn);

    expect(emptyBtn).toHaveClass("active");
    expect(validBtn).not.toHaveClass("active");
  });

  it("disables input and button during loading", () => {
    mockUseStatistics.mockReturnValue({
      data: null,
      loading: true,
      error: null,
      refetch: vi.fn(),
    });

    render(<StatisticsDemo />);

    expect(screen.getByLabelText("Numbers (comma-separated)")).toBeDisabled();
    expect(screen.getByRole("button", { name: /calculating/i })).toBeDisabled();
  });

  it("clears error when new calculation succeeds", async () => {
    const mockError: IpcError = {
      code: "empty_input",
      message: "empty input",
    };
    const mockData = createMockResult();

    // Start with error
    mockUseStatistics.mockReturnValue({
      data: null,
      loading: false,
      error: mockError,
      refetch: vi.fn(),
    });

    const { rerender } = render(<StatisticsDemo />);

    expect(screen.getByText("Error")).toBeInTheDocument();

    // Switch to success
    mockUseStatistics.mockReturnValue({
      data: mockData,
      loading: false,
      error: null,
      refetch: vi.fn(),
    });

    rerender(<StatisticsDemo />);

    await waitFor(() => {
      expect(screen.queryByText("Error")).not.toBeInTheDocument();
    });

    expect(screen.getByText("Resultados")).toBeInTheDocument();
  });
});