import * as assert from 'assert';
import { describeProfile } from '../../profileStatus';

suite('describeProfile', () => {
  test('describeProfile_when_project_chose_then_marked_automatic', () => {
    const status = describeProfile({
      profile: 'twincat',
      displayName: 'Beckhoff TwinCAT 3',
      source: 'project',
    });

    assert.strictEqual(status.text, 'IronPLC: twincat (auto)');
    assert.ok(status.tooltip.includes('Beckhoff TwinCAT 3'));
    assert.ok(status.tooltip.includes('Chosen automatically'));
  });

  test('describeProfile_when_user_chose_then_names_setting', () => {
    const status = describeProfile({
      profile: 'twincat',
      displayName: 'Beckhoff TwinCAT 3',
      source: 'given',
    });

    assert.strictEqual(status.text, 'IronPLC: twincat');
    assert.ok(status.tooltip.includes('Set by ironplc.profile'));
  });

  test('describeProfile_when_default_then_says_default', () => {
    const status = describeProfile({
      profile: 'iec61131-3-ed2',
      displayName: 'IEC 61131-3:2003 (Edition 2)',
      source: 'default',
    });

    assert.strictEqual(status.text, 'IronPLC: iec61131-3-ed2');
    assert.ok(status.tooltip.includes('The default'));
  });
});
