/**
 * Main App component.
 * Composes the StatisticsDemo feature.
 */

import { StatisticsDemo } from "../features/StatisticsDemo/StatisticsDemo";
import "./App.css";

function App(): React.ReactElement {
  return (
    <main className="container">
      <StatisticsDemo />
    </main>
  );
}

export default App;