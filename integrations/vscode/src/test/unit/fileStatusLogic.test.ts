import * as assert from 'assert';
import { FileStatusDisplay, FileStatusResult, FileStatusTracker, fileStatusDisplay } from '../../fileStatusLogic';

suite('fileStatusDisplay', () => {
  test('fileStatusDisplay_when_checked_then_nothing', () => {
    assert.strictEqual(fileStatusDisplay({ status: 'checked' }), undefined);
  });

  test('fileStatusDisplay_when_outside_project_then_says_so', () => {
    assert.match(fileStatusDisplay({ status: 'outsideProject' })!.text, /Not in TwinCAT project/);
  });

  test('fileStatusDisplay_when_no_project_then_says_so', () => {
    assert.match(fileStatusDisplay({ status: 'noProject' })!.text, /No TwinCAT project/);
  });

  test('fileStatusDisplay_when_answer_has_no_status_then_nothing', () => {
    assert.strictEqual(fileStatusDisplay({}), undefined);
  });
});

suite('FileStatusTracker', () => {
  /** What is on display, last. */
  let shown: FileStatusDisplay | undefined;
  const show = (display: FileStatusDisplay | undefined) => {
    shown = display;
  };

  setup(() => {
    shown = undefined;
  });

  test('update_when_file_outside_project_then_shown', async () => {
    const asked: string[] = [];
    const tracker = new FileStatusTracker(async (uri) => {
      asked.push(uri);
      return { status: 'outsideProject' };
    }, show);

    await tracker.update('file:///a.TcPOU');

    assert.deepStrictEqual(asked, ['file:///a.TcPOU']);
    assert.match(shown!.text, /Not in TwinCAT project/);
  });

  test('update_when_no_active_file_then_hidden_without_asking', async () => {
    let asked = 0;
    const tracker = new FileStatusTracker(async () => {
      asked++;
      return { status: 'outsideProject' };
    }, show);
    await tracker.update('file:///a.TcPOU');

    await tracker.update(undefined);

    assert.strictEqual(asked, 1);
    assert.strictEqual(shown, undefined);
  });

  test('update_when_earlier_answer_arrives_last_then_ignored', async () => {
    const answers = new Map<string, (result: FileStatusResult) => void>();
    const tracker = new FileStatusTracker(
      uri => new Promise(resolve => answers.set(uri, resolve)),
      show
    );
    const first = tracker.update('file:///stale.TcPOU');
    const second = tracker.update('file:///listed.TcPOU');

    answers.get('file:///listed.TcPOU')!({ status: 'checked' });
    await second;
    answers.get('file:///stale.TcPOU')!({ status: 'outsideProject' });
    await first;

    assert.strictEqual(shown, undefined);
  });

  test('update_when_request_fails_then_hidden', async () => {
    const tracker = new FileStatusTracker(() => Promise.reject(new Error('stopped')), show);

    await tracker.update('file:///a.TcPOU');

    assert.strictEqual(shown, undefined);
  });
});
