/**
 * The voice as a row of bars: the newest sound in the middle, running outwards. Without sound it is a row of dots;
 * while the last words are worked out, a ripple goes through it.
 */
export class Waves {
  private readonly context: CanvasRenderingContext2D;
  private readonly heights: number[];
  private readonly past: number[] = [];
  private frame = 0;
  private last = 0;
  private due = 0;
  mode: "listening" | "finishing" = "listening";

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly level: () => number,
    private readonly bars = 15,
    private readonly bar = 3,
    private readonly gap = 3,
  ) {
    this.context = canvas.getContext("2d")!;
    this.heights = new Array(bars).fill(0);
  }

  start() {
    cancelAnimationFrame(this.frame);
    this.heights.fill(0);
    this.past.length = 0;
    this.last = performance.now();
    const step = (now: number) => {
      this.move(now, Math.min(now - this.last, 100));
      this.last = now;
      this.draw();
      this.frame = requestAnimationFrame(step);
    };
    this.frame = requestAnimationFrame(step);
  }

  stop() {
    cancelAnimationFrame(this.frame);
  }

  private move(now: number, passed: number) {
    // One step outwards every 45 ms, whatever the screen's refresh rate.
    this.due += passed;
    while (this.due >= 45) {
      this.due -= 45;
      this.past.unshift(this.level());
      this.past.length = Math.min(this.past.length, this.bars);
    }
    const middle = (this.bars - 1) / 2;
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    this.heights.forEach((height, i) => {
      const away = Math.abs(i - middle);
      let target: number;
      if (this.mode === "finishing") {
        target = calm ? 0.15 : 0.12 + 0.16 * Math.max(0, Math.sin(now / 170 - i * 0.55));
      } else {
        const heard = this.past[Math.floor(away)] ?? 0;
        // Neighbouring bars differ a little, as in a real voice, and the ends taper off.
        const grain = 0.72 + 0.28 * Math.sin(i * 2.4 + now / 240);
        target = heard * grain * (1 - (away / (middle + 1)) ** 2 * 0.65);
      }
      const speed = target > height ? 45 : 130;
      this.heights[i] = height + (target - height) * (1 - Math.exp(-passed / speed));
    });
  }

  private draw() {
    const { canvas, context, bar, gap } = this;
    const { clientWidth: width, clientHeight: height } = canvas;
    const scale = devicePixelRatio;
    if (canvas.width !== Math.round(width * scale) || canvas.height !== Math.round(height * scale)) {
      canvas.width = Math.round(width * scale);
      canvas.height = Math.round(height * scale);
    }
    context.setTransform(scale, 0, 0, scale, 0, 0);
    context.clearRect(0, 0, width, height);
    context.fillStyle = getComputedStyle(canvas).color;
    const left = (width - this.bars * (bar + gap) + gap) / 2;
    context.beginPath();
    this.heights.forEach((h, i) => {
      const tall = Math.max(bar, h * height);
      context.roundRect(left + i * (bar + gap), (height - tall) / 2, bar, tall, bar / 2);
    });
    context.fill();
  }
}
