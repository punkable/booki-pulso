// ViewBox only. Booki sizes the art and paints the surface with the user's corner radius.
import { readFileSync, writeFileSync } from 'node:fs';
const brand = new URL('./brand/', import.meta.url);
const face = readFileSync(new URL('isotipo.svg',brand),'utf8')
  .replace(/ width="320".*?aria-label="Pulso"/,'');
const variants = {
  pulso: null,
  estudio: '<path stroke="#fff" stroke-width="22" stroke-linecap="round" d="M55 191h54m-20 43h54"/><path stroke="#302f35" stroke-width="13" stroke-linecap="round" d="M130 171v39"/>',
};
for (const [key,mark] of Object.entries(variants)) {
  const svg = mark ? face.replace(/<path fill="#fff"[^>]*\/>/,mark) : face;
  if (mark && svg === face) throw new Error('Review the new play mark');
  writeFileSync(new URL('dock/'+key+'.svg',brand),svg);
}
