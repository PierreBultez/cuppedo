import { Component, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatCardModule } from '@angular/material/card';
import { MatChipsModule } from '@angular/material/chips';
import { MatTableModule } from '@angular/material/table';
import { RouterLink } from '@angular/router';
import { type ListAdminOrdersParams, listAdminOrdersResource } from '@cuppedo/sdk-angular';

@Component({
  selector: 'cup-admin-orders-list',
  imports: [MatCardModule, MatTableModule, MatChipsModule, MatButtonModule, RouterLink],
  template: `
    <section aria-labelledby="orders-heading" class="space-y-6">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 id="orders-heading" class="text-2xl font-bold text-slate-950">Commandes</h1>
          <p class="mt-1 text-sm text-slate-600">
            Suivi sur les 3 axes orthogonaux : commande, paiement et expédition.
          </p>
        </div>
        <button mat-stroked-button type="button" (click)="ordersResource.reload()">
          Actualiser
        </button>
      </div>

      <mat-card appearance="outlined">
        <mat-card-content class="p-0">
          @if (ordersResource.isLoading()) {
            <p role="status" class="p-6 text-sm text-slate-500">Chargement des commandes…</p>
          } @else if (ordersResource.error()) {
            <p role="alert" class="p-6 text-sm text-red-700">
              Impossible de charger les commandes (vérifiez que l'API locale est accessible sur
              127.0.0.1:8080).
            </p>
          } @else {
            @let data = ordersResource.value();
            @if (!data || data.items.length === 0) {
              <p class="p-6 text-sm text-slate-600">Aucune commande enregistrée pour le moment.</p>
            } @else {
              <div class="overflow-x-auto">
                <table mat-table [dataSource]="data.items" class="w-full">
                  <ng-container matColumnDef="order_number">
                    <th mat-header-cell *matHeaderCellDef>Numéro</th>
                    <td mat-cell *matCellDef="let order" class="font-mono font-semibold">
                      {{ order.order_number }}
                    </td>
                  </ng-container>

                  <ng-container matColumnDef="customer">
                    <th mat-header-cell *matHeaderCellDef>Client</th>
                    <td mat-cell *matCellDef="let order">
                      <div class="font-medium">
                        {{ order.customer_first_name }} {{ order.customer_last_name }}
                      </div>
                      <div class="text-xs text-slate-500">
                        {{ order.customer_email }}
                        @if (order.buyer_company_name) {
                          · {{ order.buyer_company_name }}
                        }
                      </div>
                    </td>
                  </ng-container>

                  <ng-container matColumnDef="order_status">
                    <th mat-header-cell *matHeaderCellDef>Statut commande</th>
                    <td mat-cell *matCellDef="let order">
                      <mat-chip highlighted>{{ order.order_status }}</mat-chip>
                    </td>
                  </ng-container>

                  <ng-container matColumnDef="payment_status">
                    <th mat-header-cell *matHeaderCellDef>Statut paiement</th>
                    <td mat-cell *matCellDef="let order">
                      <mat-chip>{{ order.payment_status }}</mat-chip>
                    </td>
                  </ng-container>

                  <ng-container matColumnDef="fulfillment_status">
                    <th mat-header-cell *matHeaderCellDef>Statut expédition</th>
                    <td mat-cell *matCellDef="let order">
                      <mat-chip>{{ order.fulfillment_status }}</mat-chip>
                    </td>
                  </ng-container>

                  <ng-container matColumnDef="grand_total">
                    <th mat-header-cell *matHeaderCellDef>Total TTC</th>
                    <td mat-cell *matCellDef="let order" class="font-semibold">
                      {{ order.grand_total_display }} {{ order.grand_total.currency }}
                    </td>
                  </ng-container>

                  <ng-container matColumnDef="actions">
                    <th mat-header-cell *matHeaderCellDef>Actions</th>
                    <td mat-cell *matCellDef="let order">
                      <a mat-button color="primary" [routerLink]="['/orders', order.id]">
                        Détail
                      </a>
                    </td>
                  </ng-container>

                  <tr mat-header-row *matHeaderRowDef="displayedColumns"></tr>
                  <tr mat-row *matRowDef="let row; columns: displayedColumns"></tr>
                </table>
              </div>
            }
          }
        </mat-card-content>
      </mat-card>
    </section>
  `,
})
export class OrdersListPageComponent {
  protected readonly displayedColumns = [
    'order_number',
    'customer',
    'order_status',
    'payment_status',
    'fulfillment_status',
    'grand_total',
    'actions',
  ];

  protected readonly params = signal<ListAdminOrdersParams>({ limit: 50, offset: 0 });
  protected readonly ordersResource = listAdminOrdersResource(this.params);
}
