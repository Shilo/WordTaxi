// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest';
import { chooser } from './chooser';
import { ctrlKey } from './ctrl';
import { exchange } from './exchange';

function mount(enter = false) {
  const sample = exchange('game', { enter });
  const key = ctrlKey();
  document.body.append(sample.element, key);
  const reply = sample.element.querySelector<HTMLButtonElement>('.box button')!;
  const message = sample.element.querySelector<HTMLButtonElement>('.theirs > button')!;
  reply.focus();
  return { sample, key, reply, message };
}

function keyboard(type: 'keydown' | 'keyup', stamp: number, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent(type, { key: 'Control', code: 'ControlLeft', bubbles: true, cancelable: true, ...init });
  Object.defineProperty(event, 'timeStamp', { value: stamp });
  document.activeElement!.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
}

function tap(at: number, init?: KeyboardEventInit) {
  keyboard('keydown', at, init);
  keyboard('keyup', at + 30, init);
}

afterEach(() => {
  document.body.replaceChildren();
  window.dispatchEvent(new Event('blur'));
});

describe('Ctrl in the sample', () => {
  it('swaps immediately on the second tap, then restores from Undo', () => {
    const { sample, key } = mount();
    keyboard('keydown', 100);
    expect(key.classList.contains('down')).toBe(true);
    keyboard('keyup', 130);
    expect(key.classList.contains('down')).toBe(false);
    tap(250);
    expect(sample.element.dataset.state).toBe('theirs');
    expect(sample.element.querySelector('.draft')?.textContent).toBe('¿revancha mañana?');
    sample.element.querySelector<HTMLButtonElement>('.undo')!.click();
    expect(sample.element.dataset.state).toBe('own');
    expect(document.querySelectorAll('[role=status]')).toHaveLength(1);
  });

  it.each(['too slow', 'held', 'Ctrl+C', 'Ctrl+wheel', 'Ctrl+click', 'AltGr'])('ignores %s', (kind) => {
    const { sample, reply } = mount();
    if (kind === 'held') {
      keyboard('keydown', 100);
      keyboard('keyup', 450);
    } else {
      tap(100);
    }
    if (kind === 'Ctrl+C') {
      keyboard('keydown', 150);
      keyboard('keydown', 160, { key: 'c', code: 'KeyC', ctrlKey: true });
      keyboard('keyup', 170);
    }
    if (kind === 'Ctrl+wheel') reply.dispatchEvent(new WheelEvent('wheel', { bubbles: true, ctrlKey: true }));
    if (kind === 'Ctrl+click') reply.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }));
    if (kind === 'AltGr') {
      keyboard('keydown', 150);
      keyboard('keydown', 152, { key: 'AltGraph', code: 'AltRight', altKey: true });
      keyboard('keyup', 180);
    }
    tap(kind === 'too slow' ? 650 : 500);
    expect(sample.element.dataset.state).toBe('own');
  });

  it('targets the incoming message and shows only one active taxi', () => {
    const { sample, message } = mount();
    document.body.append(exchange('who').element);
    message.focus();
    expect(document.querySelectorAll('[data-ctrl-active] > .taxi')).toHaveLength(1);
    tap(100);
    tap(150);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
    expect(sample.element.dataset.state).toBe('own');
    tap(250);
    tap(300);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(false);
  });

  it('lets the pointer target a message, then the on-page key act on it', () => {
    const { sample, message, key } = mount();
    message.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    key.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    key.focus();
    key.click();
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
    expect(sample.element.dataset.state).toBe('own');

    // The dock is a button. Physical Ctrl there does not change the story.
    tap(100);
    tap(200);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
  });

  it('lets physical Ctrl use the indicated target after a mouse move', () => {
    const { sample, key, message } = mount();
    message.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse' }));
    key.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    key.focus();
    tap(100);
    tap(200);
    expect(sample.element.querySelector('.read')?.classList.contains('closed')).toBe(true);
  });

  it('sends only with the sample Enter button and can reset', () => {
    const { sample } = mount(true);
    tap(100);
    tap(200);
    sample.element.querySelector<HTMLButtonElement>('.enter')!.click();
    expect(sample.element.dataset.state).toBe('sent');
    expect(sample.element.querySelector('.draft')?.textContent).toBe('¿revancha mañana?');
    sample.element.querySelector<HTMLButtonElement>('.again')!.click();
    expect(sample.element.dataset.state).toBe('own');
  });
});

it('changes the facts and the translated draft when choosing another translator', () => {
  const sample = exchange('who');
  const options = chooser(sample.setTranslator);
  document.body.append(sample.element, options);
  const draft = sample.element.querySelector<HTMLButtonElement>('.box button')!;
  draft.click();
  const chatgpt = options.querySelector<HTMLInputElement>('input[value=chatgpt]')!;
  chatgpt.click();
  expect(options.querySelectorAll('.translator-sheet:not([inert])')).toHaveLength(1);
  expect(options.querySelector('.translator-sheet:not([inert])')?.textContent).toContain('Plus or Pro');
  expect(sample.element.querySelector('.draft')?.textContent).toContain('OpenAI');
});
