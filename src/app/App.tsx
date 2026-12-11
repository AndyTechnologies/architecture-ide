/**
 * Main App component.
 *
 * Two surfaces, one decision: an absent bootstrap means "no server in this process", so
 * the window says the engine is not available and nothing is dialled (S2); a published
 * bootstrap means there is one real flow to reach, and the indexing surface mounts with
 * the client the bootstrap describes.
 *
 * The business IPC is not retired here and not routed to: `StatisticsDemo` keeps its
 * `invoke` below the flow, untouched, for F6 to remove. Nothing in this file reads the
 * bootstrap twice, builds a second client or knows what gRPC is.
 */

import { IndexingFlow } from "../features/IndexingFlow/IndexingFlow";
import { StatisticsDemo } from "../features/StatisticsDemo/StatisticsDemo";
import { EngineUnavailable } from "../lib/grpc/EngineUnavailable";
import {
  DEFAULT_INDEXING_FLOW_DEPS,
  useIndexingFlow,
  type IndexingFlowDeps,
} from "../hooks/useIndexingFlow";
import "./App.css";

export interface AppProps {
  /**
   * The bootstrap reader and the client factory. Production uses the shipped pair;
   * tests supply the same shapes so no global has to be published or patched.
   */
  readonly deps?: IndexingFlowDeps;
}

function App({ deps = DEFAULT_INDEXING_FLOW_DEPS }: AppProps): React.ReactElement {
  const flow = useIndexingFlow(deps);

  return (
    <main className="container">
      {flow.engine.status === "absent" ? <EngineUnavailable /> : <IndexingFlow flow={flow} />}
      <StatisticsDemo />
    </main>
  );
}

export default App;
