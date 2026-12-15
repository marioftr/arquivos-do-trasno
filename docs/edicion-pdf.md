# Editar o texto dun PDF

Proceso seguido para editar texto directamente no PDF (pestana **Editar texto**), e o que hai que repetir cada vez que se toque.

## Como funciona

O texto cámbiase **dentro do propio fluxo de contido da páxina** (os operadores `Tj`, `TJ`, `'` e `"` do bloque `BT`), coa letra, o tamaño e a cor do orixinal. Non se pinta un rectángulo nin se pon texto por riba, salvo onde non hai texto que cambiar (dixitalizacións) ou a páxina non se pode limpar (ver límites).

1. **Escoller.** Un clic nun texto escolle a súa liña; arrastrar marca unha zona (varias liñas, parte dunha liña ou, nunha dixitalización, un oco sen texto). O visor le o texto con pdf.js (`src/lib/pdfText.ts`) e `src/lib/pdfEdit.ts` adiviña tamaño, cor e fondo.
2. **Ensaio.** Cada vez que cambia algo (zona, texto, letra, tamaño, cor, aliñado) a app chama a `pdf_edit_probe` (só lectura, co mesmo texto novo) e o motor devolve: as letras que desaparecerían, a letra do texto antigo, o seu tamaño e cor, se o texto novo se escribirá coa letra do propio PDF (`kept_font`) e que letras non se poden escribir (`bad`). O panel di a letra que se usará e avisa se algo non vale.
3. **Gardar.** `pdf_edit_text` (`crates/trasno-engine/src/pdf_edit.rs` e `pdf_inplace.rs`), por páxina:
   1. **Pasada en seco** (`Mode::Dry` de `pdf_redact::clean_page`): percorre o contido sen escribir e atopa, por zona, os grupos de letras que caen dentro (as pezas `Tj`/`TJ` da mesma liña, co seu avance antigo).
   2. **Plan** (`Plan` en `pdf_inplace.rs`): para cada grupo elixe a letra de saída e codifica o texto novo.
      - A letra do PDF (ou a que escolla o usuario con «Outra») codifícase co seu `Encoding` (WinAnsi, MacRoman, Standard e `Differences`) e o seu `ToUnicode`. Nas letras incrustadas en subconxunto só valen os glifos que están no `ToUnicode` ou que a páxina xa usa (os espazos valen sempre); as Type0 Identity-H necesitan `ToUnicode`; hai que ter ancho > 0.
      - Se a letra do PDF non pode escribir todo o texto, esa zona vai cunha das 12 letras estándar (WinAnsi) ou cunha TrueType do sistema incrustada, cambiando de `Tf` só nesa parte.
      - O aliñado (esquerda, centro, dereita) mide o avance antigo e o novo; as liñas que sobran van a bloques `q BT … ET Q` ao final da páxina.
   3. **Pasada real** (`Mode::Edit`): reescribe as pezas mantendo o mesmo bloque `BT`. Ao final de cada operador de texto compénsase o cursor (número do `TJ` = `-(avance antigo − novo)/tamaño·1000`) para que o que vén despois **non se mova**; o resto do operador (`cola`) segue á edición.
   4. Só as zonas sen texto (dixitalizacións) usan o camiño de capa: fondo escollido, imaxe repintada e texto novo por riba, co aliñado e a rotación da páxina.
   5. Se a páxina non se pode limpar (Form XObjects con texto, Type3, letras sen anchos), **cobre** a zona co fondo e o aviso di que o texto antigo segue no ficheiro; con fondo transparente non garda.
4. A copia vai a un ficheiro novo (`-editado`); o orixinal non se toca.

## Límites coñecidos

- Se a letra do PDF non ten as letras novas e o novo texto leva letras fóra da páxina de códigos 1252 (cirílico, grego, árabe, CJK), non se pode escribir: o panel di cales e non deixa gardar.
- O texto dentro de Form XObjects ou en letras Type3 non se cambia no sitio: cóbrese e avísase.
- O texto vertical ou xirado dentro da páxina non se pode escoller coa liña; hai que arrastrar unha zona.
- Nas dixitalizacións non hai texto: a zona márcase á man e o fondo escóllese.
- Imaxes CCITT ou JBIG2 baixo a zona non se poden repintar: dá erro en vez de gardar mal.
- Só na app (non hai versión web: necesita o motor en Rust).

## Como se verifica

Cada cambio nesta función repite as tres capas:

1. **Motor** (`cargo test -p trasno-engine`): `pdf_inplace` (codec, subconxuntos, `ToUnicode`) e `tests/it/pdf_edit.rs`: cambio na mesma letra, o resto da liña e as seguintes non se moven, borrar, bytes WinAnsi, letra de reserva, letras imposibles, Helvetica sen anchos, cobertura, varias liñas, cor e tamaño, aliñados con anchos exactos, páxinas xiradas 0/90/180/270, imaxe, texto OCR invisible, letra do sistema, letra propia, Type0 en subconxunto e ensaio. `pdf_edit_real` repite as liñas de PDF reais (Word, Edge/Skia, pdf-lib).
2. **App real** (`node scripts/e2e/run.mjs pdf-editar`): fai clic e arrastra de verdade no visor, edita, garda e le o resultado con pdf.js (texto antigo fóra, novo dentro, **a letra incrustada orixinal segue**, resto igual, orixinal byte a byte). Cobre Word, Edge, pdf-lib en varias páxinas (A4, A5 e xirada), aliñado á dereita, páxina que só se pode tapar e dixitalización medida en píxeles.
3. **Regresión de Tapar** (`pdf-ferramentas`): `clean_page` é compartido.

## Contextos de proba

PDF de Word (Calibri, Times, Arial e Courier New incrustadas), de Edge (Skia), de pdf-lib (Helvetica sen anchos, varios tamaños de páxina, páxina xirada, fondo de cor), PDF feito á man con tipografía antiga e unha dixitalización só con imaxe. Os ficheiros están en `crates/trasno-engine/tests/fixtures/pdf/` sen datos persoais.
