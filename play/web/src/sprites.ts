import type {Specie, TypeName} from '@pkmn/data';

import {element} from './dom';
import {figure} from './figure';
import {TYPE_COLOURS} from './palette';

const ORIGIN = 'https://play.pokemonshowdown.com';

const loadedSprites = new Set<string>();
const failedSprites = new Set<string>();
const loadedIcons = new Set<string>();
const failedIcons = new Set<string>();

interface SpriteOptions {
  back?: boolean;
  shiny?: boolean;
}

function toId(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9]/g, '');
}

function spriteId(species: Specie): string {
  const base = toId(species.baseSpecies);
  const forme = base === species.id ? '' : `-${toId(species.forme)}`;
  let id = `${base}${forme}`;
  if (id.endsWith('totem')) id = id.slice(0, -5);
  if (id === 'greninja-bond') id = 'greninja';
  if (id === 'rockruff-dusk') id = 'rockruff';
  if (id.endsWith('-')) id = id.slice(0, -1);
  return id;
}

function spriteUrls(species: Specie, {back = false, shiny = false}: SpriteOptions): string[] {
  const id = spriteId(species);
  const side = back ? '-back' : '';
  const shine = shiny ? '-shiny' : '';
  return [
    `${ORIGIN}/sprites/ani${side}${shine}/${id}.gif`,
    `${ORIGIN}/sprites/gen5${side}${shine}/${id}.png`,
  ];
}

function imageElement(source: string): HTMLImageElement {
  const image = document.createElement('img');
  image.alt = '';
  image.decoding = 'async';
  image.draggable = false;
  if (source) image.src = source;
  return image;
}

export function sprite(
  species: Specie,
  types: readonly TypeName[],
  options: SpriteOptions = {},
): HTMLElement {
  const holder = element('span', {class: 'sprite'});
  const sources = spriteUrls(species, options);
  const key = sources.join('|');
  if (!failedSprites.has(key)) {
    const ready = sources.find(source => loadedSprites.has(source));
    if (ready !== undefined) {
      holder.append(imageElement(ready));
      return holder;
    }
    holder.append(figure(species, types));
    let next = 0;
    const image = imageElement('');
    const tryNext = () => {
      const source = sources[next];
      next += 1;
      if (source === undefined) {
        failedSprites.add(key);
        return;
      }
      image.src = source;
    };
    image.addEventListener('load', () => {
      loadedSprites.add(image.src);
      holder.replaceChildren(image);
    });
    image.addEventListener('error', tryNext);
    tryNext();
    return holder;
  }
  holder.append(figure(species, types));
  return holder;
}

export function typeIcon(type: TypeName): HTMLElement {
  const node = element('span', {class: 'type', text: type});
  node.style.setProperty('--type', TYPE_COLOURS[type]);
  const source = `${ORIGIN}/sprites/types/${encodeURIComponent(type)}.png`;
  const show = () => {
    const icon = imageElement(source);
    icon.className = 'type-icon';
    icon.alt = type;
    node.replaceChildren(icon);
    node.dataset['icon'] = 'true';
  };
  if (failedIcons.has(source)) return node;
  if (loadedIcons.has(source)) {
    show();
    return node;
  }
  const icon = imageElement(source);
  icon.addEventListener('load', () => {
    loadedIcons.add(source);
    show();
  });
  icon.addEventListener('error', () => {
    failedIcons.add(source);
  });
  return node;
}
