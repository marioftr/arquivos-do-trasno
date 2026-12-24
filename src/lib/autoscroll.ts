// Desprazamento co botón central: premer, arrastrar e a lista vai máis ou menos rápido segundo o que te separes do punto inicial.
// O webview da app non o ten de serie, así que se fai aquí para todos os paneis que se despraza.

const DEAD = 8; // píxeles arredor do punto inicial sen movemento
const SPEED = 0.22; // píxeles por fotograma e por píxel de separación

function scrollable(el: Element, axis: "x" | "y"): boolean {
  const st = getComputedStyle(el);
  const o = axis === "y" ? st.overflowY : st.overflowX;
  if (!/(auto|scroll|overlay)/.test(o)) return false;
  return axis === "y" ? el.scrollHeight > el.clientHeight + 1 : el.scrollWidth > el.clientWidth + 1;
}

/** O contenedor que se despraza máis cercano ao punto onde se premeu, ou null. */
export function scrollTarget(from: Element | null): HTMLElement | null {
  for (let el = from; el && el !== document.documentElement; el = el.parentElement) {
    if (scrollable(el, "y") || scrollable(el, "x")) return el as HTMLElement;
  }
  return null;
}

/** Os que xa usan o botón central para outra cousa (mover a imaxe, xirar o modelo 3D) quedan fóra. */
const OWN = "canvas, .stage, [data-own-middle]";

export function installAutoscroll(): () => void {
  let target: HTMLElement | null = null;
  let ox = 0;
  let oy = 0;
  let dx = 0;
  let dy = 0;
  let raf = 0;
  let cursor = "";

  const step = () => {
    if (!target) return;
    const f = (d: number) => (Math.abs(d) <= DEAD ? 0 : Math.sign(d) * (Math.abs(d) - DEAD) * SPEED);
    target.scrollLeft += f(dx);
    target.scrollTop += f(dy);
    raf = requestAnimationFrame(step);
  };
  const stop = () => {
    if (!target) return;
    target = null;
    cancelAnimationFrame(raf);
    document.body.style.cursor = cursor;
  };
  const down = (e: MouseEvent) => {
    if (e.button !== 1) return;
    const el = e.target as Element | null;
    if (el?.closest(OWN)) return;
    const t = scrollTarget(el);
    if (!t) return;
    e.preventDefault(); // quita o desprazamento propio do navegador, se o houbese
    stop();
    target = t;
    ox = e.clientX;
    oy = e.clientY;
    dx = dy = 0;
    cursor = document.body.style.cursor;
    document.body.style.cursor = "all-scroll";
    raf = requestAnimationFrame(step);
  };
  const move = (e: MouseEvent) => {
    if (!target) return;
    dx = e.clientX - ox;
    dy = e.clientY - oy;
  };
  const up = (e: MouseEvent) => e.button === 1 && stop();
  window.addEventListener("mousedown", down);
  window.addEventListener("mousemove", move);
  window.addEventListener("mouseup", up);
  window.addEventListener("blur", stop);
  return () => {
    stop();
    window.removeEventListener("mousedown", down);
    window.removeEventListener("mousemove", move);
    window.removeEventListener("mouseup", up);
    window.removeEventListener("blur", stop);
  };
}
