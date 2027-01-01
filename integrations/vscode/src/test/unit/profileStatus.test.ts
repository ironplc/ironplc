import * as assert from 'assert';
import { describeProfile } from '../../profileStatus';

suite('describeProfile', () => {
  test('describeProfile_when_configuration_file_then_offers_to_open_it', () => {
    const status = describeProfile({
      profile: 'twincat',
      displayName: 'Beckhoff TwinCAT 3',
      source: 'configuration',
      configurationFile: 'file:///plc/ironplc.toml',
    });

    assert.strictEqual(status.text, 'IronPLC: twincat');
    assert.ok(status.tooltip.includes('Beckhoff TwinCAT 3'));
    assert.ok(status.tooltip.includes('Set by the project\'s ironplc.toml'));
    assert.ok(status.tooltip.includes('Select to open'));
  });

  test('describeProfile_when_project_chose_then_says_so', () => {
    const status = describeProfile({
      profile: 'twincat',
      displayName: 'Beckhoff TwinCAT 3',
      source: 'project',
      configurationFile: null,
    });

    assert.ok(status.tooltip.includes('has a TwinCAT project'));
    assert.ok(!status.tooltip.includes('Select to open'));
  });

  test('describeProfile_when_default_then_says_how_to_change_it', () => {
    const status = describeProfile({
      profile: 'iec61131-3-ed2',
      displayName: 'IEC 61131-3:2003 (Edition 2)',
      source: 'default',
      configurationFile: null,
    });

    assert.strictEqual(status.text, 'IronPLC: iec61131-3-ed2');
    assert.ok(status.tooltip.includes('ironplc.toml'));
  });
});
