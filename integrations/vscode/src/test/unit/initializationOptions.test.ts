import * as assert from 'assert';
import { SettingReader, buildInitializationOptions } from '../../initializationOptions';

function readerFor(settings: Record<string, unknown>): SettingReader {
  return <T>(key: string, defaultValue: T): T =>
    key in settings ? (settings[key] as T) : defaultValue;
}

suite('buildInitializationOptions', () => {
  test('buildInitializationOptions_when_no_settings_then_defaults', () => {
    const options = buildInitializationOptions(readerFor({}));
    assert.deepStrictEqual(options, { dialect: 'iec61131-3-ed2', ignoredLibraries: [] });
  });

  test('buildInitializationOptions_when_ignored_libraries_set_then_sent_in_order', () => {
    const options = buildInitializationOptions(readerFor({
      dialect: 'twincat',
      ignoredLibraries: ['Tc3_Module', 'Tc2_Standard'],
    }));
    assert.deepStrictEqual(options, {
      dialect: 'twincat',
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
});
