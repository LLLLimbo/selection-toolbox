export const APP_VERSION: string = __APP_VERSION__;

export function formatVersionLabel(version: string): string {
  const trimmed = version.trim();
  if (!trimmed) return "v0.0.0";
  return trimmed.startsWith("v") ? trimmed : `v${trimmed}`;
}
