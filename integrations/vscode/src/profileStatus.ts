/**
 * What the status bar shows about the profile the language server checks the
 * workspace with.
 */

/** The answer to the language server's `ironplc/profile` request. */
export interface ActiveProfile {
  /** The profile's name, as `ironplc.toml` spells it. */
  profile: string;
  /** The profile's human-readable name. */
  displayName: string;
  /**
   * What chose it: the client's options, the project's configuration file, a
   * project in the workspace, or nothing, which leaves the default profile.
   */
  source: 'given' | 'configuration' | 'project' | 'default';
  /** The URI of the project's configuration file, when it has one. */
  configurationFile: string | null;
}

/** The text and tooltip of a status bar item. */
export interface ProfileStatus {
  text: string;
  tooltip: string;
}

const REASONS: Record<ActiveProfile['source'], string> = {
  given: 'Set by the editor.',
  configuration: 'Set by the project\'s ironplc.toml.',
  project: 'Chosen because the workspace has a TwinCAT project.',
  default: 'The default. To use another, name it in an ironplc.toml file in the project\'s folder.',
};

/** Describes `active`, saying what chose it. */
export function describeProfile(active: ActiveProfile): ProfileStatus {
  const open = active.configurationFile ? ' Select to open ironplc.toml.' : '';
  return {
    text: `IronPLC: ${active.profile}`,
    tooltip: `IronPLC profile: ${active.displayName}. ${REASONS[active.source]}${open}`,
  };
}
