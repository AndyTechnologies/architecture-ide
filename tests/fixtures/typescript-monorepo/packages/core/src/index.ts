export interface Config {
  name: string;
  version: string;
}

export const config: Config = {
  name: "core",
  version: "1.0.0",
};

export function getConfig(): Config {
  return config;
}