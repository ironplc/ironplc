/**
 * What the status bar shows about the profile the language server checks the
 * workspace with.
 */

/** The answer to the language server's `ironplc/profile` request. */
export interface ActiveProfile {
  /** The profile's name, as the `ironplc.profile` setting spells it. */
  profile: string;
  /** The profile's human-readable name. */
  displayName: string;
  /**
   * What chose it: the user's setting, a project in the workspace, or
   * nothing, which leaves the default profile.
   */
  source: 'given' | 'project' | 'default';
}

/** The text and tooltip of a status bar item. */
export interface ProfileStatus {
  text: string;
  tooltip: string;
}

const REASONS: Record<ActiveProfile['source'], string> = {
  given: 'Set by ironplc.profile.',
  project: 'Chosen automatically because the workspace has a TwinCAT project. Set ironplc.profile to use another.',
  default: 'The default, because ironplc.profile is not set and the workspace has no TwinCAT project.',
};

/** Describes `active`, saying when it was chosen automatically. */
export function describeProfile(active: ActiveProfile): ProfileStatus {
  const automatic = active.source === 'project' ? ' (auto)' : '';
  return {
    text: `IronPLC: ${active.profile}${automatic}`,
    tooltip: `IronPLC profile: ${active.displayName}. ${REASONS[active.source]}`,
  };
}
