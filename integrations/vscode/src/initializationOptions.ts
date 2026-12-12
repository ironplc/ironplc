/**
 * Builds the `initializationOptions` the extension sends to the IronPLC
 * language server from the extension's settings.
 */

/** Reads one `ironplc.*` setting, returning `defaultValue` when it is unset. */
export type SettingReader = <T>(key: string, defaultValue: T) => T;

/** The options the language server reads at initialization. */
export interface InitializationOptions {
  /** The `ironplc.dialect` setting. */
  dialect: string;
  /** The `ironplc.ignoredLibraries` setting: library references to ignore. */
  ignoredLibraries: string[];
}

export function buildInitializationOptions(getSetting: SettingReader): InitializationOptions {
  const ignored = getSetting<unknown>('ignoredLibraries', []);
  return {
    dialect: getSetting<string>('dialect', 'iec61131-3-ed2'),
    // A hand-edited settings.json can hold anything; send only the strings.
    ignoredLibraries: Array.isArray(ignored)
      ? ignored.filter((name): name is string => typeof name === 'string')
      : [],
  };
}
