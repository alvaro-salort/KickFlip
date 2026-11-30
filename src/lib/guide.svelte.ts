import type { GuideId } from './guide';

let open = $state(false);
let active = $state<GuideId>('inicio');

export const guide = {
  get open(): boolean {
    return open;
  },
  get active(): GuideId {
    return active;
  },
  show(id: GuideId = 'inicio'): void {
    active = id;
    open = true;
  },
  close(): void {
    open = false;
  },
  setActive(id: GuideId): void {
    active = id;
  }
};
