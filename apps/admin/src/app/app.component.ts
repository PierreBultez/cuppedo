import { Component } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatToolbarModule } from '@angular/material/toolbar';
import { RouterLink, RouterOutlet } from '@angular/router';

@Component({
  selector: 'cup-admin-root',
  imports: [MatToolbarModule, MatButtonModule, RouterLink, RouterOutlet],
  template: `
    <mat-toolbar color="primary" class="flex items-center justify-between px-6">
      <div class="flex items-center gap-6">
        <a routerLink="/orders" class="text-lg font-bold tracking-tight text-inherit no-underline">
          Cuppedo Admin
        </a>
        <nav aria-label="Navigation administration">
          <a mat-button routerLink="/orders">Commandes</a>
        </nav>
      </div>
      <span class="rounded bg-white/15 px-2.5 py-1 text-xs font-medium">
        Sprint 1 · Loopback uniquement (127.0.0.1 / ::1)
      </span>
    </mat-toolbar>

    <main class="mx-auto max-w-6xl px-6 py-8">
      <router-outlet />
    </main>
  `,
})
export class AppComponent {}
