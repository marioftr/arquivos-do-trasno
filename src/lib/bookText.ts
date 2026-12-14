// Texto dun libro co énfase en Markdown mínimo (`*cursiva*`, `**negra**`; `\*` é un asterisco) a tramos para amosalo sen HTML.

export interface Span {
  t: string;
  em: boolean;
  strong: boolean;
}

export function spans(md: string): Span[] {
  const out: Span[] = [];
  let em = false;
  let strong = false;
  let cur = "";
  const flush = () => {
    if (cur) out.push({ t: cur, em, strong });
    cur = "";
  };
  for (let i = 0; i < md.length; i++) {
    const c = md[i];
    if (c === "\\" && (md[i + 1] === "*" || md[i + 1] === "\\")) {
      cur += md[i + 1];
      i++;
    } else if (c === "*") {
      let run = 0;
      while (md[i + run] === "*") run++;
      flush();
      let n = run;
      if (n >= 2) {
        strong = !strong;
        n -= 2;
      }
      if (n >= 1) em = !em;
      i += run - 1;
    } else cur += c;
  }
  flush();
  return out;
}
