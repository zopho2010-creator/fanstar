// Writes gateway/components/icons.json: the pictures components may use, taken from Lucide (ISC). `node tools/icons.mjs`
import {existsSync, readFileSync, writeFileSync} from 'node:fs';
const names = `activity alarm-clock archive arrow-down arrow-left arrow-right arrow-up baby banknote bed bell bike bird book book-marked book-open bookmark bot briefcase brush bug bus cake calculator
calendar calendar-check calendar-days calendar-heart camera car cat chart-column chart-line chart-pie check chef-hat chevron-down chevron-left chevron-right chevron-up circle circle-check circle-dollar-sign
clapperboard clipboard-list clock cloud cloud-rain code coffee coins compass copy credit-card crown dices dog download droplet dumbbell ellipsis external-link eye file-diff file-text film fish flag flame
flower folder gamepad-2 gift globe graduation-cap grid-3x3 grip-vertical hammer hand-coins hash headphones heart history house image images info key lamp leaf lightbulb link list list-checks list-filter list-todo
lock luggage mail map map-pin medal message-circle mic minus moon mountain music notebook notebook-pen package palette paperclip party-popper pause paw-print pencil phone piggy-bank pill pin plane play plug plus
puzzle receipt refresh-cw repeat rocket ruler save scale school scissors search send server settings share-2 shield shirt shopping-bag shopping-cart shuffle smile sparkles sprout square-kanban star stethoscope
store sun swords table tag target tent thermometer ticket timer train-front trash-2 tree-pine trophy truck tv umbrella undo-2 upload user user-plus users utensils video volume-2 vote wallet watch waves wifi wine wrench x zap`.split(/\s+/);
const icons = {}, missing = [];
for (const name of names) {
  const at = name => new URL(`../web/node_modules/lucide-react/dist/esm/icons/${name}.mjs`, import.meta.url);
  if (!existsSync(at(name))) { missing.push(name); continue; }
  const other = readFileSync(at(name), 'utf8').match(/from '\.\/(.+)\.mjs'/);   // an older name of another picture
  const {__iconData} = await import(at(other ? other[1] : name));
  icons[name] = __iconData.node.map(([tag, {key: _key, ...attrs}]) => `<${tag} ${Object.entries(attrs).map(([k, v]) => `${k}="${v}"`).join(' ')}/>`).join('');
}
writeFileSync(new URL('../gateway/components/icons.json', import.meta.url), '{\n' + Object.entries(icons).map(([k, v]) => `${JSON.stringify(k)}: ${JSON.stringify(v)}`).join(',\n') + '\n}\n');
console.log(Object.keys(icons).length, 'icons;', 'missing:', missing.join(' ') || 'none');
