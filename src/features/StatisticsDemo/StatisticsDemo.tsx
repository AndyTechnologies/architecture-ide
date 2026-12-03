/**
 * Statistics Demo Component.
 * Allows input of numbers and displays computed statistics via Tauri IPC.
 * Demonstrates the full React -> TypeScript -> Rust -> TypeScript -> React flow.
 */

import { useState, useCallback } from "react";
import { useStatistics } from "../../hooks/useStatistics";
import type { StatisticsSummary } from "../../lib/tauri/types";
import "./StatisticsDemo.css";

const DEFAULT_VALUES = [1, 2, 3, 4, 5];
const NON_FINITE_EXAMPLE = "1, NaN, 3";
const EMPTY_EXAMPLE = "";
const TOO_MANY_NOTE = "Too many values test skipped (would need >1,000,000 values)";

interface StatItem {
  label: string;
  key: keyof StatisticsSummary;
  format?: (value: number) => string;
}

const STAT_ITEMS: StatItem[] = [
  { label: "Count", key: "count", format: (v) => v.toLocaleString() },
  { label: "Sum", key: "sum" },
  { label: "Mean", key: "mean" },
  { label: "Median", key: "median" },
  { label: "Min", key: "min" },
  { label: "Max", key: "max" },
  { label: "Std Dev (pop.)", key: "stdDev" },
];

export function StatisticsDemo(): React.ReactElement {
  const [input, setInput] = useState<string>(DEFAULT_VALUES.join(", "));
  const [testMode, setTestMode] = useState<"valid" | "empty" | "non_finite" | "too_many">(
    "valid",
  );

  // Parse input string to number array
  const parseValues = useCallback((str: string): number[] => {
    return str
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s.length > 0)
      .map((s) => {
        // Handle special values for testing
        const lower = s.toLowerCase();
        if (lower === "nan") return NaN;
        if (lower === "infinity" || lower === "+infinity") return Infinity;
        if (lower === "-infinity") return -Infinity;
        return Number(s);
      });
  }, []);

  const values = parseValues(input);
  const { data, loading, error, refetch } = useStatistics(values);

  const handleCalculate = useCallback(() => {
    refetch();
  }, [refetch]);

  const handleTestClick = useCallback(
    (mode: "valid" | "empty" | "non_finite" | "too_many") => {
      setTestMode(mode);
      switch (mode) {
        case "valid":
          setInput(DEFAULT_VALUES.join(", "));
          break;
        case "empty":
          setInput(EMPTY_EXAMPLE);
          break;
        case "non_finite":
          setInput(NON_FINITE_EXAMPLE);
          break;
        case "too_many":
          // Don't actually create 1M+ values in the UI (performance)
          // Just show the note
          setInput(TOO_MANY_NOTE);
          break;
      }
    },
    [],
  );

  const handleInputChange = useCallback(
    (e: React.ChangeEvent<HTMLTextAreaElement>) => {
      setInput(e.target.value);
      setTestMode("valid");
    },
    [],
  );

  return (
    <div className="statistics-demo">
      <header className="demo-header">
        <h2>Statistics Calculator (Rust backend)</h2>
        <p className="demo-subtitle">
          Enter comma-separated numbers. Computation runs in Rust via Tauri IPC.
        </p>
      </header>

      <section className="demo-input-section">
        <label htmlFor="values-input" className="visually-hidden">
          Numbers (comma-separated)
        </label>
        <textarea
          id="values-input"
          className="values-input"
          value={input}
          onChange={handleInputChange}
          placeholder="e.g., 1, 2, 3, 4, 5"
          rows={3}
          disabled={loading}
        />
        <div className="button-group">
          <button
            className="btn btn-primary"
            onClick={handleCalculate}
            disabled={loading}
          >
            {loading ? "Calculating..." : "Calcular"}
          </button>
        </div>
      </section>

      <section className="demo-test-buttons">
        <span className="test-label">Probar errores:</span>
        <div className="test-buttons">
          <button
            className={`btn btn-test ${testMode === "valid" ? "active" : ""}`}
            onClick={() => handleTestClick("valid")}
          >
            Caso válido
          </button>
          <button
            className={`btn btn-test ${testMode === "empty" ? "active" : ""}`}
            onClick={() => handleTestClick("empty")}
          >
            empty_input
          </button>
          <button
            className={`btn btn-test ${testMode === "non_finite" ? "active" : ""}`}
            onClick={() => handleTestClick("non_finite")}
          >
            non_finite_value
          </button>
          <button
            className={`btn btn-test ${testMode === "too_many" ? "active" : ""}`}
            onClick={() => handleTestClick("too_many")}
          >
            too_many_values
          </button>
        </div>
        {testMode === "too_many" && (
          <p className="too-many-note">{TOO_MANY_NOTE}</p>
        )}
      </section>

      {error && (
        <section className="demo-error" role="alert">
          <h3>Error</h3>
          <div className="error-code">Código: <code>{error.code}</code></div>
          <div className="error-message">Mensaje: {error.message}</div>
        </section>
      )}

      {data && !loading && (
        <section className="demo-results" aria-live="polite">
          <h3>Resultados</h3>
          <table className="results-table">
            <thead>
              <tr>
                <th>Estadística</th>
                <th>Valor</th>
              </tr>
            </thead>
            <tbody>
              {STAT_ITEMS.map((item) => (
                <tr key={item.key}>
                  <td>{item.label}</td>
                  <td>
                    {item.format
                      ? item.format(data[item.key])
                      : data[item.key].toString()}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {!loading && !data && !error && (
        <section className="demo-empty">
          <p>Presiona "Calcular" para ver los resultados.</p>
        </section>
      )}
    </div>
  );
}