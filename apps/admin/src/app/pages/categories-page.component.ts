import {
  CdkDrag,
  type CdkDragDrop,
  type CdkDragMove,
  CdkDragPreview,
  CdkDropList,
} from '@angular/cdk/drag-drop';
import { Component, computed, DOCUMENT, effect, inject, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatCardModule } from '@angular/material/card';
import { MatDividerModule } from '@angular/material/divider';
import { MatTreeModule } from '@angular/material/tree';
import {
  type AdminCategoryTreeNodeDto,
  GelyanAPIService,
  type UpdateAdminCategoryRequestDto,
} from '@gelyan/sdk-angular';
import { firstValueFrom } from 'rxjs';

import { AdminAuthService } from '../core/admin-auth.service';
import { formatAdminApiError } from '../core/admin-error';
import { AdminScopeService } from '../core/admin-scope.service';
import { ConfirmActionService } from '../core/confirm-action.service';

interface CategoryEditSnapshot {
  name: string;
  slug: string;
  description: string;
  metaTitle: string;
  metaDescription: string;
  isActive: boolean;
  includeInMenu: boolean;
  position: number;
}

function flattenNodes(
  nodes: readonly AdminCategoryTreeNodeDto[],
  out: AdminCategoryTreeNodeDto[] = [],
): AdminCategoryTreeNodeDto[] {
  for (const node of nodes) {
    out.push(node);
    if (node.children.length > 0) {
      flattenNodes(node.children, out);
    }
  }
  return out;
}

/**
 * Category under the pointer when a drag ends. Sorting is disabled on the drop list, so the drop
 * target is the node the category was released ON (never an index whose meaning depends on the
 * drag direction). The CDK drag preview has `pointer-events: none`, so it is never the hit.
 */
export function categoryIdAtPoint(
  doc: Pick<Document, 'elementFromPoint'>,
  point: { x: number; y: number },
): string | null {
  const hit = doc.elementFromPoint(point.x, point.y);
  return hit?.closest('[data-category-id]')?.getAttribute('data-category-id') ?? null;
}

function isDescendant(
  ancestor: AdminCategoryTreeNodeDto,
  candidateId: string,
): boolean {
  for (const child of ancestor.children) {
    if (child.id === candidateId || isDescendant(child, candidateId)) {
      return true;
    }
  }
  return false;
}

@Component({
  selector: 'gelyan-admin-categories-page',
  imports: [
    CdkDrag,
    CdkDragPreview,
    CdkDropList,
    MatButtonModule,
    MatCardModule,
    MatDividerModule,
    MatTreeModule,
  ],
  template: `
    <section aria-labelledby="categories-heading" class="space-y-6">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 id="categories-heading" class="text-2xl font-bold text-slate-950">
            Catégories (arbre <code>ltree</code>)
          </h1>
          <p class="mt-1 text-sm text-slate-600">
            Glissez-déposez une catégorie sur une autre pour la déplacer (ou utilisez le sélecteur
            de parent). Tout renommage de slug ou déplacement crée automatiquement des redirections
            301 pour la catégorie et tous ses descendants.
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-3">
          @if (scopeService.allStores().length > 0) {
            <label for="cat-store-select" class="sr-only">Boutique</label>
            <select
              id="cat-store-select"
              [value]="selectedStoreId()"
              (change)="onStoreSelect($any($event.target).value)"
              class="rounded border border-slate-300 bg-white px-3 py-1.5 text-sm"
            >
              @for (store of scopeService.allStores(); track store.id) {
                <option [value]="store.id">{{ store.name }} ({{ store.locale }})</option>
              }
            </select>
          }
          <button mat-stroked-button type="button" (click)="reloadTree()" [disabled]="busy()">
            Actualiser
          </button>
        </div>
      </div>

      @if (statusMessage()) {
        <div
          role="status"
          aria-live="polite"
          class="rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-950"
        >
          {{ statusMessage() }}
        </div>
      }

      @if (errorMessage()) {
        <div
          role="alert"
          class="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-900"
        >
          {{ errorMessage() }}
        </div>
      }

      <div class="grid gap-6 lg:grid-cols-12">
        <div class="space-y-6 lg:col-span-5">
          <mat-card appearance="outlined">
            <mat-card-header>
              <mat-card-title>Arborescence</mat-card-title>
            </mat-card-header>
            <mat-card-content class="mt-4">
              @if (loading()) {
                <p role="status" class="text-sm text-slate-500">Chargement de l'arbre…</p>
              } @else if (roots().length === 0) {
                <p class="text-sm text-slate-600">Aucune catégorie pour cette boutique.</p>
              } @else {
                <p
                  class="mb-2 rounded-lg px-3 py-2 text-xs"
                  [class.bg-slate-50]="!draggedCategory()"
                  [class.text-slate-600]="!draggedCategory()"
                  [class.bg-slate-900]="draggedCategory()"
                  [class.text-white]="draggedCategory()"
                  data-testid="drag-hint"
                  aria-live="polite"
                >
                  {{ dragHint() }}
                </p>
                <div
                  cdkDropList
                  cdkDropListSortingDisabled
                  [cdkDropListData]="flatCategories()"
                  (cdkDropListDropped)="onDropCategory($event)"
                  class="space-y-1"
                >
                  <mat-tree [dataSource]="roots()" [childrenAccessor]="childrenAccessor">
                    <mat-nested-tree-node *matTreeNodeDef="let node">
                      <div
                        cdkDrag
                        [cdkDragData]="node"
                        [attr.data-category-id]="node.id"
                        [attr.data-drop-state]="rowState(node)"
                        [cdkDragDisabled]="!node.parent_id || busy()"
                        (cdkDragStarted)="onCategoryDragStarted(node)"
                        (cdkDragMoved)="onCategoryDragMoved($event)"
                        (cdkDragEnded)="onCategoryDragEnded()"
                        class="my-1 flex w-full items-center justify-between gap-2 rounded-lg border-2 px-3 py-2 text-sm transition-colors"
                        [class.border-emerald-600]="rowState(node) === 'drop-valid'"
                        [class.bg-emerald-50]="rowState(node) === 'drop-valid'"
                        [class.border-red-500]="rowState(node) === 'drop-invalid'"
                        [class.bg-red-50]="rowState(node) === 'drop-invalid'"
                        [class.opacity-40]="rowState(node) === 'dragging'"
                        [class.border-dashed]="rowState(node) === 'dragging'"
                        [class.border-slate-400]="rowState(node) === 'dragging'"
                        [class.border-slate-900]="rowState(node) === 'selected'"
                        [class.bg-slate-100]="rowState(node) === 'selected'"
                        [class.border-slate-200]="rowState(node) === 'idle'"
                        [class.bg-white]="rowState(node) === 'idle' || rowState(node) === 'dragging'"
                      >
                        <div
                          *cdkDragPreview
                          class="flex items-center gap-2 rounded-lg border-2 border-slate-900 bg-white px-3 py-2 text-sm font-semibold text-slate-950 shadow-xl"
                        >
                          <span aria-hidden="true">⋮⋮</span> {{ node.name }}
                        </div>
                        <button
                          type="button"
                          (click)="selectCategory(node)"
                          class="flex min-w-0 flex-1 items-center gap-2 text-left"
                        >
                          <span
                            class="cursor-grab text-slate-400"
                            aria-hidden="true"
                            [title]="node.parent_id ? 'Glisser pour déplacer' : 'Racine'"
                          >
                            ⋮⋮
                          </span>
                          <span
                            class="truncate text-slate-950"
                            [class.font-semibold]="node.children.length > 0"
                            [class.font-medium]="node.children.length === 0"
                          >
                            {{ node.name }}
                          </span>
                          @if (node.is_store_root) {
                            <span
                              class="rounded bg-blue-100 px-1.5 py-0.5 text-[10px] font-semibold text-blue-900"
                            >
                              Racine
                            </span>
                          }
                          @if (!node.is_active) {
                            <span
                              class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-700"
                            >
                              Inactive
                            </span>
                          }
                        </button>
                        @if (rowState(node) === 'drop-valid') {
                          <span
                            class="shrink-0 rounded bg-emerald-600 px-2 py-0.5 text-[11px] font-semibold text-white"
                          >
                            Déposer ici
                          </span>
                        } @else if (rowState(node) === 'drop-invalid') {
                          <span
                            class="shrink-0 rounded bg-red-600 px-2 py-0.5 text-[11px] font-semibold text-white"
                          >
                            Impossible ici
                          </span>
                        } @else {
                          <span class="shrink-0 text-xs text-slate-500">
                            {{ node.product_count }} prod.
                          </span>
                        }
                      </div>
                      @if (node.children.length > 0) {
                        <div class="ml-5 border-l border-slate-200 pl-3" role="group">
                          <ng-container matTreeNodeOutlet></ng-container>
                        </div>
                      }
                    </mat-nested-tree-node>
                  </mat-tree>
                </div>
              }
            </mat-card-content>
          </mat-card>

          <mat-card appearance="outlined">
            <mat-card-header>
              <mat-card-title>Racine de la boutique</mat-card-title>
            </mat-card-header>
            <mat-card-content class="mt-3 space-y-3">
              <div class="flex items-end gap-2">
                <div class="flex-1">
                  <label for="store-root-select" class="block text-xs font-medium text-slate-700">
                    <code>stores.root_category_id</code>
                  </label>
                  <select
                    id="store-root-select"
                    [disabled]="!auth.canWriteCatalogSchema() || busy()"
                    [value]="rootCategoryId() ?? ''"
                    (change)="onSetStoreRoot($any($event.target).value, $any($event.target))"
                    class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-1.5 text-sm disabled:bg-slate-100"
                  >
                    @for (cat of flatCategories(); track cat.id) {
                      <option [value]="cat.id" [selected]="rootCategoryId() === cat.id">
                        {{ '— '.repeat(cat.depth) }}{{ cat.name }} ({{ cat.slug }})
                      </option>
                    }
                  </select>
                </div>
              </div>
              @if (!auth.canWriteCatalogSchema()) {
                <p class="text-xs text-amber-800">
                  La modification de la racine boutique est réservée aux rôles <code>admin</code> /
                  <code>super_admin</code>.
                </p>
              }
            </mat-card-content>
          </mat-card>

          <mat-card appearance="outlined">
            <mat-card-header>
              <mat-card-title>Nouvelle catégorie</mat-card-title>
            </mat-card-header>
            <mat-card-content class="mt-4">
              <form (submit)="createCategory($event)" class="space-y-3">
                <div>
                  <label for="new-cat-parent" class="block text-xs font-medium text-slate-700">
                    Catégorie parente
                  </label>
                  <select
                    id="new-cat-parent"
                    [value]="newParentId()"
                    (change)="newParentId.set($any($event.target).value)"
                    class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-1.5 text-sm"
                  >
                    @for (cat of flatCategories(); track cat.id) {
                      <option [value]="cat.id">
                        {{ '— '.repeat(cat.depth) }}{{ cat.name }}
                      </option>
                    }
                  </select>
                </div>
                <div>
                  <label for="new-cat-name" class="block text-xs font-medium text-slate-700">
                    Nom
                  </label>
                  <input
                    id="new-cat-name"
                    type="text"
                    required
                    [value]="newName()"
                    (input)="newName.set($any($event.target).value)"
                    placeholder="ex: Accessoires"
                    class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                  />
                </div>
                <div>
                  <label for="new-cat-slug" class="block text-xs font-medium text-slate-700">
                    Slug URL
                  </label>
                  <input
                    id="new-cat-slug"
                    type="text"
                    required
                    [value]="newSlug()"
                    (input)="newSlug.set($any($event.target).value)"
                    placeholder="ex: accessoires"
                    class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                  />
                </div>
                <button
                  mat-flat-button
                  type="submit"
                  class="w-full"
                  [disabled]="busy() || !newName().trim() || !newSlug().trim() || !selectedStoreId()"
                >
                  Créer la catégorie
                </button>
              </form>
            </mat-card-content>
          </mat-card>
        </div>

        <div class="lg:col-span-7">
          <mat-card appearance="outlined">
            <mat-card-header>
              <mat-card-title>
                @if (selectedCategory(); as cat) {
                  Édition : {{ cat.name }}
                } @else {
                  Sélectionnez une catégorie
                }
              </mat-card-title>
            </mat-card-header>
            <mat-card-content class="mt-4">
              @if (selectedCategory(); as cat) {
                <div class="mb-4 rounded-lg border border-slate-200 bg-slate-50 p-3 text-xs text-slate-700">
                  <p>
                    <strong>Chemin canonique storefront :</strong>
                    <code>/c/{{ cat.canonical_path || '(racine)' }}</code>
                  </p>
                  <p class="mt-1">
                    <strong>Chemin <code>ltree</code> :</strong>
                    <code class="break-all">{{ cat.ltree_path }}</code>
                  </p>
                </div>

                <form (submit)="saveCategory($event)" class="space-y-4">
                  <div class="grid gap-4 sm:grid-cols-2">
                    <div>
                      <label for="edit-cat-name" class="block text-xs font-medium text-slate-700">
                        Nom
                      </label>
                      <input
                        id="edit-cat-name"
                        type="text"
                        required
                        [value]="editName()"
                        (input)="editName.set($any($event.target).value)"
                        class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                      />
                    </div>
                    <div>
                      <label for="edit-cat-slug" class="block text-xs font-medium text-slate-700">
                        Slug (génère des 301 au renommage)
                      </label>
                      <input
                        id="edit-cat-slug"
                        type="text"
                        required
                        [value]="editSlug()"
                        (input)="editSlug.set($any($event.target).value)"
                        class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                      />
                    </div>
                  </div>

                  <div>
                    <label for="edit-cat-desc" class="block text-xs font-medium text-slate-700">
                      Description
                    </label>
                    <textarea
                      id="edit-cat-desc"
                      rows="3"
                      [value]="editDescription()"
                      (input)="editDescription.set($any($event.target).value)"
                      class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                    ></textarea>
                  </div>

                  <div class="grid gap-4 sm:grid-cols-2">
                    <div>
                      <label for="edit-cat-meta-title" class="block text-xs font-medium text-slate-700">
                        Meta title
                      </label>
                      <input
                        id="edit-cat-meta-title"
                        type="text"
                        [value]="editMetaTitle()"
                        (input)="editMetaTitle.set($any($event.target).value)"
                        class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                      />
                    </div>
                    <div>
                      <label for="edit-cat-pos" class="block text-xs font-medium text-slate-700">
                        Position
                      </label>
                      <input
                        id="edit-cat-pos"
                        type="number"
                        [value]="editPosition()"
                        (input)="editPosition.set(+$any($event.target).value || 0)"
                        class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm"
                      />
                    </div>
                  </div>

                  <div class="flex flex-wrap gap-6 text-sm text-slate-700">
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        [checked]="editIsActive()"
                        (change)="editIsActive.set($any($event.target).checked)"
                      />
                      Active
                    </label>
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        [checked]="editIncludeInMenu()"
                        (change)="editIncludeInMenu.set($any($event.target).checked)"
                      />
                      Afficher dans le menu
                    </label>
                  </div>

                  <div class="flex flex-wrap items-center gap-3 pt-2">
                    <button
                      mat-flat-button
                      type="submit"
                      [disabled]="busy() || !isEditDirty()"
                    >
                      Enregistrer les modifications
                    </button>
                    @if (!cat.is_store_root) {
                      <button
                        mat-stroked-button
                        type="button"
                        [disabled]="busy()"
                        (click)="deleteSelectedCategory()"
                      >
                        Supprimer cette catégorie
                      </button>
                    }
                  </div>
                </form>

                @if (cat.parent_id) {
                  <mat-divider class="my-6!" />
                  <div class="space-y-3">
                    <h2 class="text-sm font-semibold text-slate-900">
                      Déplacer dans l'arbre (recalcul <code>ltree</code> + 301 descendants)
                    </h2>
                    <div class="flex flex-wrap items-end gap-3">
                      <div class="min-w-60 flex-1">
                        <label for="move-target-parent" class="block text-xs font-medium text-slate-700">
                          Nouveau parent
                        </label>
                        <select
                          id="move-target-parent"
                          [value]="moveTargetParentId()"
                          (change)="moveTargetParentId.set($any($event.target).value)"
                          class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-1.5 text-sm"
                        >
                          @for (candidate of validMoveParents(); track candidate.id) {
                            <option [value]="candidate.id">
                              {{ '— '.repeat(candidate.depth) }}{{ candidate.name }}
                            </option>
                          }
                        </select>
                      </div>
                      <button
                        mat-stroked-button
                        type="button"
                        [disabled]="
                          busy() ||
                          !moveTargetParentId() ||
                          moveTargetParentId() === cat.parent_id
                        "
                        (click)="moveSelectedCategory()"
                      >
                        Déplacer
                      </button>
                    </div>
                  </div>
                }
              } @else {
                <p class="text-sm text-slate-600">
                  Cliquez sur une catégorie dans l'arborescence à gauche pour modifier ses propriétés
                  ou la déplacer.
                </p>
              }
            </mat-card-content>
          </mat-card>
        </div>
      </div>
    </section>
  `,
})
export class CategoriesPageComponent {
  protected readonly auth = inject(AdminAuthService);
  protected readonly scopeService = inject(AdminScopeService);
  private readonly api = inject(GelyanAPIService);
  private readonly confirmAction = inject(ConfirmActionService);
  private readonly document = inject(DOCUMENT);

  protected readonly childrenAccessor = (node: AdminCategoryTreeNodeDto) => node.children;
  protected readonly hasChild = (_: number, node: AdminCategoryTreeNodeDto) =>
    node.children.length > 0;

  protected readonly selectedStoreId = signal<string>('');
  protected readonly roots = signal<AdminCategoryTreeNodeDto[]>([]);
  protected readonly rootCategoryId = signal<string | null>(null);
  protected readonly selectedCategoryId = signal<string | null>(null);
  protected readonly loading = signal(false);
  protected readonly busy = signal(false);
  protected readonly statusMessage = signal<string | null>(null);
  protected readonly errorMessage = signal<string | null>(null);

  protected readonly flatCategories = computed(() => flattenNodes(this.roots()));
  protected readonly selectedCategory = computed(
    () => this.flatCategories().find((c) => c.id === this.selectedCategoryId()) ?? null,
  );
  /** Category being dragged and the category currently under the pointer (live feedback). */
  protected readonly draggedCategory = signal<AdminCategoryTreeNodeDto | null>(null);
  protected readonly dropTargetId = signal<string | null>(null);

  protected readonly dropTarget = computed(() => {
    const id = this.dropTargetId();
    return id ? (this.flatCategories().find((c) => c.id === id) ?? null) : null;
  });

  protected readonly dragHint = computed(() => {
    const dragged = this.draggedCategory();
    if (!dragged) {
      return 'Astuce : attrapez une catégorie par ⋮⋮ et relâchez-la SUR la catégorie qui doit devenir son parent.';
    }
    const target = this.dropTarget();
    if (!target) {
      return `Déplacement de « ${dragged.name} » : survolez la catégorie parente souhaitée.`;
    }
    const reason = this.invalidDropReason(dragged, target);
    return reason
      ? `Impossible de déposer « ${dragged.name} » dans « ${target.name} » : ${reason}.`
      : `Relâchez pour placer « ${dragged.name} » dans « ${target.name} ».`;
  });

  protected rowState(
    node: AdminCategoryTreeNodeDto,
  ): 'dragging' | 'drop-valid' | 'drop-invalid' | 'selected' | 'idle' {
    const dragged = this.draggedCategory();
    if (dragged) {
      if (dragged.id === node.id) return 'dragging';
      if (this.dropTargetId() === node.id) {
        return this.invalidDropReason(dragged, node) ? 'drop-invalid' : 'drop-valid';
      }
    }
    return this.selectedCategoryId() === node.id ? 'selected' : 'idle';
  }

  /** Why `dragged` cannot be dropped into `target` (or `null` when the move is allowed). */
  private invalidDropReason(
    dragged: AdminCategoryTreeNodeDto,
    target: AdminCategoryTreeNodeDto,
  ): string | null {
    if (target.id === dragged.id) return "c'est la même catégorie";
    if (target.id === dragged.parent_id) return "c'est déjà son parent";
    if (isDescendant(dragged, target.id)) return "c'est une de ses sous-catégories";
    return null;
  }

  protected onCategoryDragStarted(node: AdminCategoryTreeNodeDto): void {
    this.draggedCategory.set(node);
    this.dropTargetId.set(null);
  }

  protected onCategoryDragMoved(event: Pick<CdkDragMove, 'pointerPosition'>): void {
    this.dropTargetId.set(categoryIdAtPoint(this.document, event.pointerPosition));
  }

  protected onCategoryDragEnded(): void {
    this.draggedCategory.set(null);
    this.dropTargetId.set(null);
  }

  protected readonly validMoveParents = computed(() => {
    const current = this.selectedCategory();
    if (!current) return [];
    return this.flatCategories().filter(
      (c) => c.id !== current.id && !isDescendant(current, c.id),
    );
  });

  // Create form
  protected readonly newParentId = signal('');
  protected readonly newName = signal('');
  protected readonly newSlug = signal('');

  // Edit form + dirty snapshot
  private readonly editSnapshot = signal<CategoryEditSnapshot | null>(null);
  protected readonly editName = signal('');
  protected readonly editSlug = signal('');
  protected readonly editDescription = signal('');
  protected readonly editMetaTitle = signal('');
  protected readonly editMetaDescription = signal('');
  protected readonly editIsActive = signal(true);
  protected readonly editIncludeInMenu = signal(true);
  protected readonly editPosition = signal(0);
  protected readonly moveTargetParentId = signal('');

  protected readonly isEditDirty = computed(() => {
    const snap = this.editSnapshot();
    if (!snap) return false;
    return (
      this.editName() !== snap.name ||
      this.editSlug() !== snap.slug ||
      this.editDescription() !== snap.description ||
      this.editMetaTitle() !== snap.metaTitle ||
      this.editMetaDescription() !== snap.metaDescription ||
      this.editIsActive() !== snap.isActive ||
      this.editIncludeInMenu() !== snap.includeInMenu ||
      this.editPosition() !== snap.position
    );
  });

  constructor() {
    effect(() => {
      const store = this.scopeService.activeStore();
      if (store && !this.selectedStoreId()) {
        this.selectedStoreId.set(store.id);
        void this.loadTree(store.id);
      }
    });
  }

  protected onStoreSelect(storeId: string): void {
    this.selectedStoreId.set(storeId);
    this.selectedCategoryId.set(null);
    void this.loadTree(storeId);
  }

  protected reloadTree(): void {
    const storeId = this.selectedStoreId();
    if (storeId) {
      void this.loadTree(storeId);
    }
  }

  protected selectCategory(node: AdminCategoryTreeNodeDto): void {
    this.selectedCategoryId.set(node.id);
    const snap: CategoryEditSnapshot = {
      name: node.name,
      slug: node.slug,
      description: node.description ?? '',
      metaTitle: node.meta_title ?? '',
      metaDescription: node.meta_description ?? '',
      isActive: node.is_active,
      includeInMenu: node.include_in_menu,
      position: node.position,
    };
    this.editSnapshot.set(snap);
    this.editName.set(snap.name);
    this.editSlug.set(snap.slug);
    this.editDescription.set(snap.description);
    this.editMetaTitle.set(snap.metaTitle);
    this.editMetaDescription.set(snap.metaDescription);
    this.editIsActive.set(snap.isActive);
    this.editIncludeInMenu.set(snap.includeInMenu);
    this.editPosition.set(snap.position);
    this.moveTargetParentId.set(node.parent_id ?? '');
  }

  protected async onDropCategory(
    event: Pick<CdkDragDrop<AdminCategoryTreeNodeDto[]>, 'item' | 'dropPoint'>,
  ): Promise<void> {
    const dragged = event.item.data as AdminCategoryTreeNodeDto | undefined;
    const targetId = categoryIdAtPoint(this.document, event.dropPoint);
    const target = this.flatCategories().find((c) => c.id === targetId);
    if (!dragged || !target || !dragged.parent_id || dragged.id === target.id) {
      return;
    }
    const reason = this.invalidDropReason(dragged, target);
    if (reason) {
      if (target.id !== dragged.parent_id) {
        this.errorMessage.set(`Déplacement impossible : ${reason}.`);
      }
      return;
    }
    await this.executeMove(dragged, target, target.children.length);
  }

  protected async moveSelectedCategory(): Promise<void> {
    const cat = this.selectedCategory();
    const target = this.flatCategories().find((c) => c.id === this.moveTargetParentId());
    if (!cat || !target || target.id === cat.parent_id) return;
    await this.executeMove(cat, target, 0);
  }

  private async executeMove(
    cat: AdminCategoryTreeNodeDto,
    newParent: AdminCategoryTreeNodeDto,
    newPosition: number,
  ): Promise<void> {
    const storeId = this.selectedStoreId();
    if (!storeId) return;
    const confirmed = await this.confirmAction.confirm({
      title: `Déplacer « ${cat.name} » sous « ${newParent.name} » ?`,
      message:
        "Les URL de cette catégorie et de toutes ses sous-catégories changent ; des redirections 301 sont créées depuis les anciennes adresses.",
      confirmLabel: 'Déplacer',
    });
    if (!confirmed) return;
    const newParentId = newParent.id;
    this.busy.set(true);
    this.errorMessage.set(null);
    this.statusMessage.set(null);
    try {
      await firstValueFrom(
        this.api.moveAdminCategory(cat.id, {
          store_id: storeId,
          new_parent_id: newParentId,
          new_position: newPosition,
        }),
      );
      this.statusMessage.set(
        `Catégorie « ${cat.name} » déplacée (chemins ltree et redirections 301 mis à jour).`,
      );
      await this.loadTree(storeId);
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, 'Impossible de déplacer la catégorie.'));
    } finally {
      this.busy.set(false);
    }
  }

  protected async createCategory(event: Event): Promise<void> {
    event.preventDefault();
    const storeId = this.selectedStoreId();
    if (!storeId) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    this.statusMessage.set(null);
    try {
      const parentId = this.newParentId() || this.rootCategoryId() || null;
      const created = await firstValueFrom(
        this.api.createAdminCategory({
          store_id: storeId,
          parent_id: parentId,
          name: this.newName().trim(),
          slug: this.newSlug().trim(),
          is_active: true,
          include_in_menu: true,
          position: 0,
        }),
      );
      this.newName.set('');
      this.newSlug.set('');
      this.statusMessage.set(`Catégorie « ${created.name} » créée.`);
      await this.loadTree(storeId);
      const found = this.flatCategories().find((c) => c.id === created.id);
      if (found) this.selectCategory(found);
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, 'Impossible de créer la catégorie.'));
    } finally {
      this.busy.set(false);
    }
  }

  protected async saveCategory(event: Event): Promise<void> {
    event.preventDefault();
    const cat = this.selectedCategory();
    const snap = this.editSnapshot();
    const storeId = this.selectedStoreId();
    if (!cat || !snap || !storeId || !this.isEditDirty()) return;

    const payload: UpdateAdminCategoryRequestDto = { store_id: storeId };
    if (this.editName() !== snap.name) payload.name = this.editName().trim();
    if (this.editSlug() !== snap.slug) payload.slug = this.editSlug().trim();
    if (this.editDescription() !== snap.description) {
      if (this.editDescription().trim() === '') {
        payload.clear_description = true;
      } else {
        payload.description = this.editDescription().trim();
      }
    }
    if (this.editMetaTitle() !== snap.metaTitle) {
      if (this.editMetaTitle().trim() === '') {
        payload.clear_meta_title = true;
      } else {
        payload.meta_title = this.editMetaTitle().trim();
      }
    }
    if (this.editMetaDescription() !== snap.metaDescription) {
      if (this.editMetaDescription().trim() === '') {
        payload.clear_meta_description = true;
      } else {
        payload.meta_description = this.editMetaDescription().trim();
      }
    }
    if (this.editIsActive() !== snap.isActive) payload.is_active = this.editIsActive();
    if (this.editIncludeInMenu() !== snap.includeInMenu) {
      payload.include_in_menu = this.editIncludeInMenu();
    }
    if (this.editPosition() !== snap.position) payload.position = this.editPosition();

    this.busy.set(true);
    this.errorMessage.set(null);
    this.statusMessage.set(null);
    try {
      await firstValueFrom(this.api.updateAdminCategory(cat.id, payload));
      this.statusMessage.set('Catégorie enregistrée (seuls les champs modifiés ont été envoyés).');
      await this.loadTree(storeId);
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible d'enregistrer la catégorie."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async deleteSelectedCategory(): Promise<void> {
    const cat = this.selectedCategory();
    const storeId = this.selectedStoreId();
    if (!cat || !storeId) return;
    const confirmed = await this.confirmAction.confirm({
      title: `Supprimer la catégorie « ${cat.name} » ?`,
      message:
        'La catégorie, ses URL et ses redirections seront supprimées définitivement ; les produits liés en sont retirés.',
      confirmLabel: 'Supprimer définitivement',
      destructive: true,
    });
    if (!confirmed) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    this.statusMessage.set(null);
    try {
      await firstValueFrom(this.api.deleteAdminCategory(cat.id));
      this.selectedCategoryId.set(null);
      this.editSnapshot.set(null);
      this.statusMessage.set(`Catégorie « ${cat.name} » supprimée.`);
      await this.loadTree(storeId);
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, 'Impossible de supprimer la catégorie.'));
    } finally {
      this.busy.set(false);
    }
  }

  protected async onSetStoreRoot(categoryId: string, select?: HTMLSelectElement): Promise<void> {
    const storeId = this.selectedStoreId();
    if (!storeId || !categoryId || !this.auth.canWriteCatalogSchema()) return;
    const target = this.flatCategories().find((c) => c.id === categoryId);
    const confirmed = await this.confirmAction.confirm({
      title: `Faire de « ${target?.name ?? categoryId} » la racine de la boutique ?`,
      message:
        "Toute l'arborescence visible de la boutique et les URL de ses catégories en dépendent.",
      confirmLabel: 'Changer la racine',
    });
    if (!confirmed) {
      // Put the select back on the current root (the DOM kept the operator's choice).
      if (select) select.value = this.rootCategoryId() ?? '';
      return;
    }
    this.busy.set(true);
    this.errorMessage.set(null);
    this.statusMessage.set(null);
    try {
      await firstValueFrom(
        this.api.setAdminStoreRootCategory(storeId, { root_category_id: categoryId }),
      );
      this.statusMessage.set('Catégorie racine de la boutique mise à jour.');
      await this.loadTree(storeId);
    } catch (err) {
      this.errorMessage.set(
        formatAdminApiError(err, 'Impossible de modifier la racine de la boutique.'),
      );
    } finally {
      this.busy.set(false);
    }
  }

  private async loadTree(storeId: string): Promise<void> {
    this.loading.set(true);
    this.errorMessage.set(null);
    try {
      const res = await firstValueFrom(this.api.getAdminCategoryTree({ store_id: storeId }));
      this.roots.set(res.roots);
      this.rootCategoryId.set(res.root_category_id ?? null);
      const flat = flattenNodes(res.roots);
      if (!this.newParentId() && (res.root_category_id || flat[0])) {
        this.newParentId.set(res.root_category_id ?? flat[0]!.id);
      }
      const prevId = this.selectedCategoryId();
      if (prevId) {
        const refreshed = flat.find((c) => c.id === prevId);
        if (refreshed) {
          this.selectCategory(refreshed);
        }
      } else if (flat[0]) {
        this.selectCategory(flat[0]);
      }
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de charger l'arbre."));
    } finally {
      this.loading.set(false);
    }
  }
}
