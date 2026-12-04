import { getConfig } from "@monorepo/core";

export interface APIConfig {
  port: number;
  config: ReturnType<typeof getConfig>;
}

export const apiConfig: APIConfig = {
  port: 3000,
  config: getConfig(),
};

export function handler(req: Request): Response {
  return new Response(JSON.stringify({ ok: true }), {
    headers: { "Content-Type": "application/json" },
  });
}