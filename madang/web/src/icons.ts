import { Component, input } from '@angular/core';
import sprite from './icons.svg';

/** Puts the shapes of all icons into the page, once. */
export function addIcons() {
  const icons = new DOMParser().parseFromString(sprite,'image/svg+xml').documentElement;
  for (const symbol of icons.querySelectorAll('symbol')) symbol.id = `icon-${symbol.id}`;
  icons.setAttribute('width','0');
  icons.setAttribute('height','0');
  icons.setAttribute('class','icon-shapes');
  icons.setAttribute('aria-hidden','true');
  document.body.prepend(document.importNode(icons,true));
}

@Component({
  selector: 'madang-icon',
  template: `<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><use [attr.href]="'#icon-' + name()"/></svg>`,
})
export class CarbonIcon {
  readonly name = input.required<string>();
}
