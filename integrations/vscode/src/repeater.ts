/**
 * Repeats an action, and skips a turn while the last one has not finished.
 *
 * The server answers requests in order, so requests it cannot keep up with
 * would queue up, and stopping the program would have to wait for all of them.
 */
export class Repeater {
  private timer: ReturnType<typeof setInterval> | undefined;
  private busy = false;

  constructor(private readonly intervalMs: number, private readonly action: () => Promise<void>) {}

  start(): void {
    this.timer = setInterval(() => this.takeTurn(), this.intervalMs);
  }

  stop(): void {
    clearInterval(this.timer);
  }

  private async takeTurn(): Promise<void> {
    if (this.busy) {
      return;
    }
    this.busy = true;
    try {
      await this.action();
    }
    finally {
      this.busy = false;
    }
  }
}
