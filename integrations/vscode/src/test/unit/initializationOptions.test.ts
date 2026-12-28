import * as assert from 'assert';
import { SettingReader, buildInitializationOptions } from '../../initializationOptions';

function readerFor(settings: Record<string, unknown>): SettingReader {
  return <T>(key: string, defaultValue: T): T =>
    key in settings ? (settings[key] as T) : defaultValue;
}

suite('buildInitializationOptions', () => {
  test('buildInitializationOptions_when_no_settings_then_defaults', () => {
    const options = buildInitializationOptions(readerFor({}));
    assert.deepStrictEqual(options, {
      profile: '',
      dialect: '',
      baseSet: '',
      ignoredLibraries: [],
    });
  });

  test('buildInitializationOptions_when_ignored_libraries_set_then_sent_in_order', () => {
    const options = buildInitializationOptions(readerFor({
      dialect: 'twincat',
      ignoredLibraries: ['Tc3_Module', 'Tc2_Standard'],
    }));
    assert.deepStrictEqual(options, {
      profile: '',
      dialect: 'twincat',
      baseSet: '',
      ignoredLibraries: ['Tc3_Module', 'Tc2_Standard'],
    });
  });

  test('buildInitializationOptions_when_ignored_libraries_not_array_then_empty', () => {
    const options = buildInitializationOptions(readerFor({ ignoredLibraries: 'Tc3_Module' }));
    assert.deepStrictEqual(options.ignoredLibraries, []);
  });

  test('buildInitializationOptions_when_ignored_libraries_has_non_strings_then_skipped', () => {
    const options = buildInitializationOptions(readerFor({ ignoredLibraries: [1, 'Tc3_Module', null] }));
    assert.deepStrictEqual(options.ignoredLibraries, ['Tc3_Module']);
  });

  test('buildInitializationOptions_when_profile_is_the_default_one_then_still_sent', () => {
    const options = buildInitializationOptions(readerFor({ profile: 'iec61131-3-ed2' }));
    assert.strictEqual(options.profile, 'iec61131-3-ed2');
  });

  test('buildInitializationOptions_when_profile_and_base_set_set_then_sent', () => {
    const options = buildInitializationOptions(readerFor({ profile: 'twincat', baseSet: 'codesys' }));
    assert.strictEqual(options.profile, 'twincat');
    assert.strictEqual(options.dialect, '');
    assert.strictEqual(options.baseSet, 'codesys');
  });
});
