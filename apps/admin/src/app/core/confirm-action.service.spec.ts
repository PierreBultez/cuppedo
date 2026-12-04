import { TestBed } from '@angular/core/testing';
import { MATERIAL_ANIMATIONS } from '@angular/material/core';

import { ConfirmActionService } from './confirm-action.service';

describe('ConfirmActionService', () => {
  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [{ provide: MATERIAL_ANIMATIONS, useValue: { animationsDisabled: true } }],
    });
  });

  afterEach(() => {
    document.querySelectorAll('.cdk-overlay-container').forEach((el) => el.remove());
  });

  async function answerWith(buttonLabel: string): Promise<boolean> {
    const service = TestBed.inject(ConfirmActionService);
    const answer = service.confirm({
      title: 'Supprimer le brouillon « KPG-1 » ?',
      message: 'Action irréversible.',
      confirmLabel: 'Supprimer définitivement',
      destructive: true,
    });
    await new Promise((resolve) => setTimeout(resolve));
    TestBed.tick();
    const dialog = document.querySelector('gelyan-confirm-action-dialog') as HTMLElement;
    expect(dialog.textContent).toContain('Supprimer le brouillon « KPG-1 » ?');
    expect(dialog.textContent).toContain('Action irréversible.');
    const button = Array.from(dialog.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === buttonLabel,
    ) as HTMLButtonElement;
    button.click();
    TestBed.tick();
    return answer;
  }

  it('resolves true only when the operator confirms', async () => {
    expect(await answerWith('Supprimer définitivement')).toBe(true);
  });

  it('resolves false when the operator cancels', async () => {
    expect(await answerWith('Annuler')).toBe(false);
  });
});
