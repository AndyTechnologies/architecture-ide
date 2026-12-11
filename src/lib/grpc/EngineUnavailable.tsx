/**
 * The state the UI renders instead of connecting.
 *
 * The bootstrap is absent when the host had no server to publish — the bind or the
 * credential failed, the script ran in a subframe, the page origin is not allowlisted,
 * or the credential was already invalidated (`docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md`
 * §2). The contract's sentence is the whole recovery story: no event, no promise and no
 * retry — absence means "no server in this process".
 *
 * So this component is inert on purpose. It starts nothing, offers no action that could
 * re-read the bootstrap, imports nothing from `src/lib/tauri/` (the business IPC is F6's
 * to retire, not a fallback for this) and therefore creates no transport and no request.
 * A restart is the recovery the contract names: the host republishes on startup.
 *
 * Which surface mounts it is not decided here; T3 owns that.
 */
export function EngineUnavailable(): React.ReactElement {
  return (
    <section className="engine-unavailable" role="status">
      <h2>El motor no está disponible</h2>
      <p>
        Esta ventana no recibió la configuración del servidor local. Sin ella no hay
        nada a lo que conectarse, así que no se ha intentado ninguna conexión.
      </p>
      <p>Reinicia la aplicación para que el host vuelva a iniciarlo.</p>
    </section>
  );
}
