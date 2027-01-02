import { Repeater } from './repeater';
import { ProgramDisplay } from './runSession';
import { DISPLAY_INTERVAL_MS, FollowedProgram } from './variableHistoryModel';
import { createVariableHistorySource, SendRequest } from './variableHistoryRequests';

/** What a message of the Debug Adapter Protocol says that matters here. */
export type AdapterMessage =
  | { type: 'response'; command: string; success: boolean; body?: Capabilities }
  | { type: 'event'; event: string; body?: Stop };

/** What the debug adapter can do, in its response to `initialize`. */
interface Capabilities {
  supportsVariableHistoryWhileRunning?: boolean;
}

/** Why the program stopped, in a `stopped` event. */
interface Stop {
  reason?: string;
  text?: string;
}

/** The requests that make a stopped program run on. */
const RESUMING_REQUESTS = ['continue', 'next', 'stepIn', 'stepOut', 'ironplc/stepScan'];

/** How long a program runs on before the display says so, in milliseconds. Most
 *  steps are over sooner, and the display would flicker at each of them. */
const RUNNING_DELAY_MS = 200;

/**
 * Shows the program of one debug session in the Variables History view
 * (specs/design/variable-history.md §5.1).
 *
 * It learns what the program does from the messages of the debug adapter.
 */
export class DebuggedProgram {
  private answersWhileRunning = false;
  /** The program as the display shows it. Undefined until it starts. */
  private program: FollowedProgram | undefined;
  /** Why the program stopped at a fault, if it did. */
  private fault: string | undefined;
  private runningDelay: ReturnType<typeof setTimeout> | undefined;
  private readonly updates = new Repeater(DISPLAY_INTERVAL_MS, async () => this.program?.refresh());

  constructor(
    private readonly name: string,
    private readonly send: SendRequest,
    private readonly display: Pick<ProgramDisplay, 'follow'>,
  ) {}

  /** Takes in a message that the debug adapter sent. */
  receive(message: AdapterMessage): void {
    if (message.type === 'event') {
      this.receiveEvent(message.event, message.body);
    }
    else if (message.type === 'response' && message.success) {
      this.receiveAnswer(message.command, message.body);
    }
  }

  /** Ends the program. The adapter does not say so when a person ends the
   *  session, so this must be called at the end of every session. */
  end(): void {
    this.leaveRunning();
    this.program?.setState('ended', this.fault);
  }

  private receiveAnswer(command: string, body?: Capabilities): void {
    if (command === 'initialize') {
      this.answersWhileRunning = body?.supportsVariableHistoryWhileRunning === true;
    }
    else if (command === 'configurationDone') {
      // The program starts when the breakpoints are set.
      this.program = this.display.follow(this.name, createVariableHistorySource(this.send, this.answersWhileRunning));
      this.runOn();
    }
    else if (RESUMING_REQUESTS.includes(command)) {
      this.runOn();
    }
  }

  private receiveEvent(event: string, body?: Stop): void {
    if (event === 'stopped') {
      this.stop(body);
    }
    else if (event === 'continued') {
      this.runOn();
    }
    else if (event === 'terminated') {
      this.end();
    }
  }

  private runOn(): void {
    this.leaveRunning();
    this.fault = undefined;
    this.runningDelay = setTimeout(() => {
      this.program?.setState('running');
      if (this.answersWhileRunning) {
        this.updates.start();
      }
    }, RUNNING_DELAY_MS);
  }

  private stop(body?: Stop): void {
    this.leaveRunning();
    if (body?.reason === 'exception') {
      this.fault = body.text;
      this.program?.setState('fault', this.fault);
    }
    else {
      this.program?.setState('paused');
    }
    void this.program?.refresh();
  }

  private leaveRunning(): void {
    clearTimeout(this.runningDelay);
    this.updates.stop();
  }
}
