import { getConfig } from "@monorepo/core";

export interface UIConfig {
  theme: string;
  config: ReturnType<typeof getConfig>;
}

export const uiConfig: UIConfig = {
  theme: "dark",
  config: getConfig(),
};

export function Button({ children }: { children: React.ReactNode }) {
  return <button className="btn">{children}</button>;
}