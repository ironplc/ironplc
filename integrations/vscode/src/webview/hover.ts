/** A box beside the mouse pointer that says what a variable held in a scan. */
export class Hover {
  private readonly box = document.createElement('div');
  private readonly scan = document.createElement('div');
  private readonly value = document.createElement('div');

  constructor(parent: HTMLElement) {
    this.box.className = 'hover';
    this.box.hidden = true;
    this.value.className = 'value';
    this.box.append(this.scan, this.value);
    parent.append(this.box);
  }

  /** Shows the texts at `left`, below `sparkline` or, if there is no room,
   *  above it. The box never starts outside of the window. */
  show(scan: string, value: string, left: number, sparkline: DOMRect): void {
    this.scan.textContent = scan;
    this.value.textContent = value;
    this.box.hidden = false;

    const { offsetWidth: width, offsetHeight: height } = this.box;
    const isRoomBelow = sparkline.bottom + height <= window.innerHeight;
    this.box.style.left = `${Math.min(left, window.innerWidth - width)}px`;
    this.box.style.top = `${isRoomBelow ? sparkline.bottom : Math.max(0, sparkline.top - height)}px`;
  }

  hide(): void {
    this.box.hidden = true;
  }

  remove(): void {
    this.box.remove();
  }
}
