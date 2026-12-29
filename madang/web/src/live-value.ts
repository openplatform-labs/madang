import { Directive, ElementRef, effect, inject, input } from '@angular/core';

/** A server refresh must never assign to an active IME composition or reset a caret for the same value. */
@Directive({
  selector: '[madangValue]',
  host: {'(compositionstart)':'composing = true', '(compositionend)':'compositionEnded()'},
})
export class LiveValue {
  readonly madangValue = input.required<string>();
  private readonly control = inject<ElementRef<HTMLInputElement|HTMLTextAreaElement>>(ElementRef).nativeElement;
  composing = false;
  constructor() {
    effect(() => {
      const value = this.madangValue();
      if (!this.composing && this.control.value !== value) this.control.value = value;
    });
  }
  compositionEnded() { this.composing = false; }
}
