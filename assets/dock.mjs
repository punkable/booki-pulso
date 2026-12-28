// ViewBox only. Booki sizes the art and paints the surface with the user's corner radius.
import { readFileSync, writeFileSync } from 'node:fs';
const brand = new URL('./brand/', import.meta.url);
const face = readFileSync(new URL('isotipo.svg',brand),'utf8')
  .replace(/ width="320".*?aria-label="Pulso"/,'');
const variants = {
  pulso: null,
  live: '<circle cx="103" cy="210" r="47" fill="#e33043" stroke="#fff" stroke-width="12"/>',
  paused: '<path stroke="#fff" stroke-width="26" stroke-linecap="round" d="M74 180v64m54-64v64"/>',
  estudio: '<path stroke="#fff" stroke-width="22" stroke-linecap="round" d="M55 191h54m-20 43h54"/><path stroke="#302f35" stroke-width="13" stroke-linecap="round" d="M130 171v39"/>',
  export: '<path fill="none" stroke="#fff" stroke-width="19" stroke-linecap="round" stroke-linejoin="round" d="M100 224v-57l-34 32m34-32 34 32m-76 48h84"/>',
};
for (const [key,mark] of Object.entries(variants)) {
  const svg = mark ? face.replace(/<path fill="#fff"[^>]*\/>/,mark) : face;
  if (mark && svg === face) throw new Error('Review the new play mark');
  writeFileSync(new URL('dock/'+key+'.svg',brand),svg);
}
