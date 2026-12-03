/**
 * Events / Channels placeholder.
 *
 * No hay necesidad real de events/channels actualmente (S6);
 * se documenta la receta en ARCHITECTURE.md (T4).
 *
 * Cuando una funcionalidad requiera notificaciones push, progreso o streams:
 * - Events: usar `listen` / `emit` de `@tauri-apps/api/event` para notificaciones simples.
 * - Channels: usar `Channel` de `@tauri-apps/api/core` para streams ordenados,
 *   progreso o resultados parciales (backpressure built-in).
 *
 * Ambos requieren registro en capabilities y cleanup en useEffect.
 * No implementar hasta que exista una necesidad concreta.
 */

// Exporta nada intencionalmente.