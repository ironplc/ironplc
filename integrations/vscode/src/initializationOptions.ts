/**
 * Builds the `initializationOptions` the extension sends to the IronPLC
 * language server from the extension's settings.
 */

/** Reads one `ironplc.*` setting, returning `defaultValue` when it is unset. */
export type SettingReader = <T>(key: string, defaultValue: T) => T;

/** The options the language server reads at initialization. */
export interface InitializationOptions {
  /**
   * The `ironplc.profile` setting. Empty means the user chose none, so the
   * language server chooses from the projects in the workspace.
   */
  profile: string;
  /**
   * The `ironplc.dialect` setting. Empty means the profile's dialect; a
   * dialect replaces only the profile's language flags.
   */
  dialect: string;
  /** The `ironplc.baseSet` setting. Empty means the profile's base set. */
  baseSet: string;
  /** The `ironplc.ignoredLibraries` setting: library references to ignore. */
  ignoredLibraries: string[];
}

export function buildInitializationOptions(getSetting: SettingReader): InitializationOptions {
  const ignored = getSetting<unknown>('ignoredLibraries', []);
  return {
    profile: getSetting<string>('profile', ''),
    dialect: getSetting<string>('dialect', ''),
    baseSet: getSetting<string>('baseSet', ''),
    // A hand-edited settings.json can hold anything; send only the strings.
    ignoredLibraries: Array.isArray(ignored)
      ? ignored.filter((name): name is string => typeof name === 'string')
      : [],
  };
}
