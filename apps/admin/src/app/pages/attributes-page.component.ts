import { Component, computed, inject, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatCardModule } from '@angular/material/card';
import { MatChipsModule } from '@angular/material/chips';
import { MatDividerModule } from '@angular/material/divider';
import { MatTabsModule } from '@angular/material/tabs';
import {
  type AdminAttributeDefinitionDto,
  type AdminAttributeSetDto,
  GelyanAPIService,
  listAdminAttributeSetsResource,
  listAdminAttributesResource,
} from '@gelyan/sdk-angular';
import { firstValueFrom } from 'rxjs';

import { AdminAuthService } from '../core/admin-auth.service';
import { formatAdminApiError } from '../core/admin-error';
import { ConfirmActionService } from '../core/confirm-action.service';

const ATTRIBUTE_DATA_TYPES = [
  'text',
  'textarea',
  'int',
  'decimal',
  'boolean',
  'date',
  'select',
  'multiselect',
] as const;

@Component({
  selector: 'gelyan-admin-attributes-page',
  imports: [MatButtonModule, MatCardModule, MatChipsModule, MatDividerModule, MatTabsModule],
  template: `
    <section aria-labelledby="attributes-heading" class="space-y-6">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 id="attributes-heading" class="text-2xl font-bold text-slate-950">
            Attributs &amp; Jeux d'attributs
          </h1>
          <p class="mt-1 text-sm text-slate-600">
            Catalogue hybride JSONB typé : définitions d'attributs, options/swatches et jeux
            d'attributs. Les flags cherchable/filtrable sont synchronisés automatiquement vers
            Meilisearch CE.
          </p>
        </div>
        <button mat-stroked-button type="button" (click)="reloadAll()" [disabled]="busy()">
          Actualiser
        </button>
      </div>

      @if (!canEditSchema()) {
        <div
          role="status"
          class="rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-950"
        >
          Mode lecture seule (rôle <code>{{ auth.admin()?.role_code }}</code>) : la création et la
          modification du schéma des attributs et des jeux d'attributs sont réservées aux rôles
          <code>admin</code> et <code>super_admin</code>.
        </div>
      }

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

      <mat-tab-group>
        <mat-tab label="Définitions d'attributs">
          <div class="mt-6 grid gap-6 lg:grid-cols-3">
            <mat-card appearance="outlined" class="lg:col-span-2">
              <mat-card-header>
                <mat-card-title>Attributs existants</mat-card-title>
              </mat-card-header>
              <mat-card-content class="mt-4 space-y-4">
                @if (attributesResource.isLoading()) {
                  <p role="status" class="text-sm text-slate-500">Chargement des attributs…</p>
                } @else if (attributes().length === 0) {
                  <p class="text-sm text-slate-600">Aucun attribut défini.</p>
                } @else {
                  @for (attr of attributes(); track attr.id) {
                    <div class="rounded-lg border border-slate-200 p-4">
                      <div class="flex flex-wrap items-start justify-between gap-3">
                        <div>
                          <div class="flex flex-wrap items-center gap-2">
                            <span class="font-semibold text-slate-950">
                              {{ labelFr(attr.label_i18n) || attr.code }}
                            </span>
                            <code class="rounded bg-slate-100 px-1.5 py-0.5 text-xs text-slate-700">
                              {{ attr.code }}
                            </code>
                            <span
                              class="rounded bg-blue-50 px-2 py-0.5 text-xs font-medium text-blue-900"
                            >
                              {{ attr.data_type }}
                            </span>
                          </div>
                          <div class="mt-2 flex flex-wrap gap-1.5 text-xs">
                            @if (attr.is_translatable) {
                              <span class="rounded bg-slate-100 px-2 py-0.5 text-slate-700">
                                Traduisible
                              </span>
                            }
                            @if (attr.is_filterable) {
                              <span class="rounded bg-emerald-100 px-2 py-0.5 text-emerald-900">
                                Filtrable
                              </span>
                            }
                            @if (attr.is_searchable) {
                              <span class="rounded bg-indigo-100 px-2 py-0.5 text-indigo-900">
                                Cherchable
                              </span>
                            }
                            @if (attr.is_required) {
                              <span class="rounded bg-amber-100 px-2 py-0.5 text-amber-950">
                                Requis
                              </span>
                            }
                          </div>
                        </div>

                        <div class="flex flex-wrap gap-2">
                          <button
                            mat-stroked-button
                            type="button"
                            [disabled]="!canEditSchema() || busy()"
                            (click)="toggleFilterable(attr)"
                          >
                            {{ attr.is_filterable ? 'Retirer filtre' : 'Rendre filtrable' }}
                          </button>
                          <button
                            mat-stroked-button
                            type="button"
                            [disabled]="!canEditSchema() || busy()"
                            (click)="toggleSearchable(attr)"
                          >
                            {{ attr.is_searchable ? 'Retirer recherche' : 'Rendre cherchable' }}
                          </button>
                          <button
                            mat-stroked-button
                            type="button"
                            [disabled]="!canEditSchema() || busy()"
                            (click)="deleteAttribute(attr)"
                          >
                            Supprimer
                          </button>
                        </div>
                      </div>

                      @if (attr.data_type === 'select' || attr.data_type === 'multiselect') {
                        <mat-divider class="my-3!" />
                        <div class="space-y-2">
                          <p class="text-xs font-semibold uppercase tracking-wide text-slate-500">
                            Options ({{ attr.options.length }})
                          </p>
                          <div class="flex flex-wrap gap-2">
                            @for (opt of attr.options; track opt.id) {
                              <span
                                class="inline-flex items-center gap-2 rounded-full border border-slate-200 bg-slate-50 px-3 py-1 text-xs text-slate-800"
                              >
                                @if (opt.swatch_value) {
                                  <span
                                    class="inline-block h-3 w-3 rounded-full border border-slate-300"
                                    [style.background-color]="opt.swatch_value"
                                  ></span>
                                }
                                <span>{{ labelFr(opt.label_i18n) || opt.code }}</span>
                                <code class="text-[11px] text-slate-500">{{ opt.code }}</code>
                                @if (canEditSchema()) {
                                  <button
                                    type="button"
                                    class="ml-1 text-slate-500 hover:text-red-700"
                                    [disabled]="busy()"
                                    (click)="deleteOption(attr.id, opt.id)"
                                    [attr.aria-label]="'Supprimer option ' + opt.code"
                                  >
                                    ×
                                  </button>
                                }
                              </span>
                            }
                          </div>

                          @if (canEditSchema()) {
                            <div class="mt-2 flex flex-wrap items-end gap-2">
                              <div>
                                <label
                                  [for]="'opt-code-' + attr.id"
                                  class="block text-xs text-slate-600"
                                >
                                  Code option
                                </label>
                                <input
                                  [id]="'opt-code-' + attr.id"
                                  type="text"
                                  placeholder="ex: bleu_nuit"
                                  [value]="optionDraft(attr.id).code"
                                  (input)="
                                    updateOptionDraft(attr.id, 'code', $any($event.target).value)
                                  "
                                  class="mt-0.5 w-32 rounded border border-slate-300 px-2 py-1 text-xs"
                                />
                              </div>
                              <div>
                                <label
                                  [for]="'opt-label-' + attr.id"
                                  class="block text-xs text-slate-600"
                                >
                                  Libellé FR
                                </label>
                                <input
                                  [id]="'opt-label-' + attr.id"
                                  type="text"
                                  placeholder="Bleu nuit"
                                  [value]="optionDraft(attr.id).labelFr"
                                  (input)="
                                    updateOptionDraft(attr.id, 'labelFr', $any($event.target).value)
                                  "
                                  class="mt-0.5 w-36 rounded border border-slate-300 px-2 py-1 text-xs"
                                />
                              </div>
                              <div>
                                <label
                                  [for]="'opt-swatch-' + attr.id"
                                  class="block text-xs text-slate-600"
                                >
                                  Swatch hex (opt.)
                                </label>
                                <input
                                  [id]="'opt-swatch-' + attr.id"
                                  type="text"
                                  placeholder="#1e3a8a"
                                  [value]="optionDraft(attr.id).swatch"
                                  (input)="
                                    updateOptionDraft(attr.id, 'swatch', $any($event.target).value)
                                  "
                                  class="mt-0.5 w-28 rounded border border-slate-300 px-2 py-1 text-xs"
                                />
                              </div>
                              <button
                                mat-stroked-button
                                type="button"
                                [disabled]="busy() || !optionDraft(attr.id).code.trim()"
                                (click)="addOption(attr.id)"
                              >
                                Ajouter option
                              </button>
                            </div>
                          }
                        </div>
                      }
                    </div>
                  }
                }
              </mat-card-content>
            </mat-card>

            <mat-card appearance="outlined">
              <mat-card-header>
                <mat-card-title>Nouvel attribut</mat-card-title>
              </mat-card-header>
              <mat-card-content class="mt-4">
                <form (submit)="createAttribute($event)" class="space-y-3">
                  <div>
                    <label for="new-attr-code" class="block text-xs font-medium text-slate-700">
                      Code (snake_case)
                    </label>
                    <input
                      id="new-attr-code"
                      type="text"
                      required
                      [disabled]="!canEditSchema() || busy()"
                      [value]="newAttrCode()"
                      (input)="newAttrCode.set($any($event.target).value)"
                      placeholder="ex: saison"
                      class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm disabled:bg-slate-100"
                    />
                  </div>

                  <div>
                    <label for="new-attr-label-fr" class="block text-xs font-medium text-slate-700">
                      Libellé (FR)
                    </label>
                    <input
                      id="new-attr-label-fr"
                      type="text"
                      required
                      [disabled]="!canEditSchema() || busy()"
                      [value]="newAttrLabelFr()"
                      (input)="newAttrLabelFr.set($any($event.target).value)"
                      placeholder="ex: Saison"
                      class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm disabled:bg-slate-100"
                    />
                  </div>

                  <div>
                    <label for="new-attr-type" class="block text-xs font-medium text-slate-700">
                      Type de donnée
                    </label>
                    <select
                      id="new-attr-type"
                      [disabled]="!canEditSchema() || busy()"
                      [value]="newAttrType()"
                      (change)="newAttrType.set($any($event.target).value)"
                      class="mt-1 w-full rounded border border-slate-300 bg-white px-3 py-1.5 text-sm disabled:bg-slate-100"
                    >
                      @for (t of dataTypes; track t) {
                        <option [value]="t">{{ t }}</option>
                      }
                    </select>
                  </div>

                  <div class="space-y-1.5 pt-1 text-sm text-slate-700">
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        [disabled]="!canEditSchema() || busy()"
                        [checked]="newAttrTranslatable()"
                        (change)="newAttrTranslatable.set($any($event.target).checked)"
                      />
                      Traduisible (<code>attributes_i18n</code>)
                    </label>
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        [disabled]="!canEditSchema() || busy()"
                        [checked]="newAttrFilterable()"
                        (change)="newAttrFilterable.set($any($event.target).checked)"
                      />
                      Filtrable dans Meilisearch CE
                    </label>
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        [disabled]="!canEditSchema() || busy()"
                        [checked]="newAttrSearchable()"
                        (change)="newAttrSearchable.set($any($event.target).checked)"
                      />
                      Cherchable dans Meilisearch CE
                    </label>
                    <label class="flex items-center gap-2">
                      <input
                        type="checkbox"
                        [disabled]="!canEditSchema() || busy()"
                        [checked]="newAttrRequired()"
                        (change)="newAttrRequired.set($any($event.target).checked)"
                      />
                      Requis à l'activation du produit
                    </label>
                  </div>

                  <button
                    mat-flat-button
                    type="submit"
                    class="w-full"
                    [disabled]="
                      !canEditSchema() || busy() || !newAttrCode().trim() || !newAttrLabelFr().trim()
                    "
                  >
                    Créer l'attribut
                  </button>
                </form>
              </mat-card-content>
            </mat-card>
          </div>
        </mat-tab>

        <mat-tab label="Jeux d'attributs">
          <div class="mt-6 grid gap-6 lg:grid-cols-3">
            <mat-card appearance="outlined" class="lg:col-span-2">
              <mat-card-header>
                <mat-card-title>Jeux existants</mat-card-title>
              </mat-card-header>
              <mat-card-content class="mt-4 space-y-4">
                @if (setsResource.isLoading()) {
                  <p role="status" class="text-sm text-slate-500">Chargement des jeux…</p>
                } @else if (attributeSets().length === 0) {
                  <p class="text-sm text-slate-600">Aucun jeu d'attributs défini.</p>
                } @else {
                  @for (set of attributeSets(); track set.id) {
                    <div class="rounded-lg border border-slate-200 p-4">
                      <div class="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <span class="font-semibold text-slate-950">{{ set.name }}</span>
                          <code class="ml-2 rounded bg-slate-100 px-1.5 py-0.5 text-xs text-slate-700">
                            {{ set.code }}
                          </code>
                        </div>
                        <button
                          mat-stroked-button
                          type="button"
                          [disabled]="!canEditSchema() || busy()"
                          (click)="deleteSet(set)"
                        >
                          Supprimer
                        </button>
                      </div>
                      <div class="mt-3 flex flex-wrap gap-1.5">
                        @for (item of set.items; track item.attribute_id) {
                          <span
                            class="rounded-full border border-slate-200 bg-slate-50 px-2.5 py-0.5 text-xs text-slate-800"
                          >
                            {{ item.attribute_code }}
                            <span class="text-slate-500">({{ item.group_name }})</span>
                          </span>
                        }
                        @if (set.items.length === 0) {
                          <span class="text-xs text-slate-500">Aucun attribut rattaché</span>
                        }
                      </div>
                    </div>
                  }
                }
              </mat-card-content>
            </mat-card>

            <mat-card appearance="outlined">
              <mat-card-header>
                <mat-card-title>Nouveau jeu d'attributs</mat-card-title>
              </mat-card-header>
              <mat-card-content class="mt-4">
                <form (submit)="createSet($event)" class="space-y-3">
                  <div>
                    <label for="new-set-code" class="block text-xs font-medium text-slate-700">
                      Code
                    </label>
                    <input
                      id="new-set-code"
                      type="text"
                      required
                      [disabled]="!canEditSchema() || busy()"
                      [value]="newSetCode()"
                      (input)="newSetCode.set($any($event.target).value)"
                      placeholder="ex: chaussures"
                      class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm disabled:bg-slate-100"
                    />
                  </div>
                  <div>
                    <label for="new-set-name" class="block text-xs font-medium text-slate-700">
                      Nom
                    </label>
                    <input
                      id="new-set-name"
                      type="text"
                      required
                      [disabled]="!canEditSchema() || busy()"
                      [value]="newSetName()"
                      (input)="newSetName.set($any($event.target).value)"
                      placeholder="ex: Chaussures & Sneakers"
                      class="mt-1 w-full rounded border border-slate-300 px-3 py-1.5 text-sm disabled:bg-slate-100"
                    />
                  </div>
                  <div>
                    <p class="text-xs font-medium text-slate-700">Attributs inclus</p>
                    <div class="mt-1.5 max-h-48 space-y-1 overflow-y-auto rounded border border-slate-200 p-2">
                      @for (attr of attributes(); track attr.id) {
                        <label class="flex items-center gap-2 text-xs text-slate-700">
                          <input
                            type="checkbox"
                            [disabled]="!canEditSchema() || busy()"
                            [checked]="newSetAttrIds().has(attr.id)"
                            (change)="toggleNewSetAttr(attr.id, $any($event.target).checked)"
                          />
                          <span>{{ labelFr(attr.label_i18n) || attr.code }}</span>
                          <code class="text-slate-500">({{ attr.code }})</code>
                        </label>
                      }
                    </div>
                  </div>
                  <button
                    mat-flat-button
                    type="submit"
                    class="w-full"
                    [disabled]="
                      !canEditSchema() || busy() || !newSetCode().trim() || !newSetName().trim()
                    "
                  >
                    Créer le jeu d'attributs
                  </button>
                </form>
              </mat-card-content>
            </mat-card>
          </div>
        </mat-tab>
      </mat-tab-group>
    </section>
  `,
})
export class AttributesPageComponent {
  protected readonly auth = inject(AdminAuthService);
  private readonly api = inject(GelyanAPIService);
  private readonly confirmAction = inject(ConfirmActionService);

  protected readonly dataTypes = ATTRIBUTE_DATA_TYPES;
  protected readonly canEditSchema = this.auth.canWriteCatalogSchema;

  protected readonly attributesResource = listAdminAttributesResource();
  protected readonly setsResource = listAdminAttributeSetsResource();

  protected readonly attributes = computed(() => this.attributesResource.value()?.items ?? []);
  protected readonly attributeSets = computed(() => this.setsResource.value()?.items ?? []);

  protected readonly busy = signal(false);
  protected readonly statusMessage = signal<string | null>(null);
  protected readonly errorMessage = signal<string | null>(null);

  protected readonly newAttrCode = signal('');
  protected readonly newAttrLabelFr = signal('');
  protected readonly newAttrType = signal<string>('select');
  protected readonly newAttrTranslatable = signal(false);
  protected readonly newAttrFilterable = signal(true);
  protected readonly newAttrSearchable = signal(true);
  protected readonly newAttrRequired = signal(false);

  protected readonly newSetCode = signal('');
  protected readonly newSetName = signal('');
  protected readonly newSetAttrIds = signal<ReadonlySet<string>>(new Set());

  private readonly optionDrafts = signal<
    Record<string, { code: string; labelFr: string; swatch: string }>
  >({});

  protected labelFr(i18n: unknown): string {
    if (i18n && typeof i18n === 'object') {
      const obj = i18n as Record<string, unknown>;
      if (typeof obj['fr'] === 'string') return obj['fr'];
      if (typeof obj['en'] === 'string') return obj['en'];
    }
    return '';
  }

  protected optionDraft(attrId: string): { code: string; labelFr: string; swatch: string } {
    return this.optionDrafts()[attrId] ?? { code: '', labelFr: '', swatch: '' };
  }

  protected updateOptionDraft(
    attrId: string,
    field: 'code' | 'labelFr' | 'swatch',
    value: string,
  ): void {
    const cur = this.optionDraft(attrId);
    this.optionDrafts.set({
      ...this.optionDrafts(),
      [attrId]: { ...cur, [field]: value },
    });
  }

  protected toggleNewSetAttr(attrId: string, checked: boolean): void {
    const next = new Set(this.newSetAttrIds());
    if (checked) {
      next.add(attrId);
    } else {
      next.delete(attrId);
    }
    this.newSetAttrIds.set(next);
  }

  protected reloadAll(): void {
    this.attributesResource.reload();
    this.setsResource.reload();
  }

  protected async createAttribute(event: Event): Promise<void> {
    event.preventDefault();
    if (!this.canEditSchema()) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    this.statusMessage.set(null);
    try {
      const code = this.newAttrCode().trim();
      const label = this.newAttrLabelFr().trim();
      await firstValueFrom(
        this.api.createAdminAttribute({
          code,
          data_type: this.newAttrType(),
          label_i18n: { fr: label },
          is_translatable: this.newAttrTranslatable(),
          is_filterable: this.newAttrFilterable(),
          is_searchable: this.newAttrSearchable(),
          is_required: this.newAttrRequired(),
          is_variant_axis: false,
          sort_order: this.attributes().length * 10,
        }),
      );
      this.newAttrCode.set('');
      this.newAttrLabelFr.set('');
      this.statusMessage.set(`Attribut « ${code} » créé.`);
      this.attributesResource.reload();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de créer l'attribut."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async toggleFilterable(attr: AdminAttributeDefinitionDto): Promise<void> {
    if (!this.canEditSchema()) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      await firstValueFrom(
        this.api.updateAdminAttribute(attr.id, { is_filterable: !attr.is_filterable }),
      );
      this.statusMessage.set(`Attribut « ${attr.code} » mis à jour.`);
      this.attributesResource.reload();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de modifier l'attribut."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async toggleSearchable(attr: AdminAttributeDefinitionDto): Promise<void> {
    if (!this.canEditSchema()) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      await firstValueFrom(
        this.api.updateAdminAttribute(attr.id, { is_searchable: !attr.is_searchable }),
      );
      this.statusMessage.set(`Attribut « ${attr.code} » mis à jour.`);
      this.attributesResource.reload();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de modifier l'attribut."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async deleteAttribute(attr: AdminAttributeDefinitionDto): Promise<void> {
    if (!this.canEditSchema()) return;
    const confirmed = await this.confirmAction.confirm({
      title: `Supprimer l'attribut « ${attr.code} » ?`,
      message:
        "L'attribut, ses options et ses liens vers les jeux d'attributs seront supprimés définitivement. Il est refusé tant qu'un produit utilise encore une valeur.",
      confirmLabel: 'Supprimer définitivement',
      destructive: true,
    });
    if (!confirmed) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      await firstValueFrom(this.api.deleteAdminAttribute(attr.id));
      this.statusMessage.set(`Attribut « ${attr.code} » supprimé.`);
      this.reloadAll();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de supprimer l'attribut."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async addOption(attrId: string): Promise<void> {
    if (!this.canEditSchema()) return;
    const draft = this.optionDraft(attrId);
    if (!draft.code.trim()) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      const swatch = draft.swatch.trim();
      await firstValueFrom(
        this.api.createAdminAttributeOption(attrId, {
          code: draft.code.trim(),
          label_i18n: { fr: draft.labelFr.trim() || draft.code.trim() },
          swatch_type: swatch ? 'color' : undefined,
          swatch_value: swatch || undefined,
          sort_order: 100,
        }),
      );
      this.optionDrafts.set({
        ...this.optionDrafts(),
        [attrId]: { code: '', labelFr: '', swatch: '' },
      });
      this.statusMessage.set(`Option « ${draft.code.trim()} » ajoutée.`);
      this.attributesResource.reload();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible d'ajouter l'option."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async deleteOption(attrId: string, optionId: string): Promise<void> {
    if (!this.canEditSchema()) return;
    const confirmed = await this.confirmAction.confirm({
      title: 'Supprimer cette option ?',
      message:
        "L'option sera supprimée définitivement. La suppression est refusée tant qu'un produit la sélectionne.",
      confirmLabel: 'Supprimer définitivement',
      destructive: true,
    });
    if (!confirmed) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      await firstValueFrom(this.api.deleteAdminAttributeOption(attrId, optionId));
      this.statusMessage.set('Option supprimée.');
      this.attributesResource.reload();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de supprimer l'option."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async createSet(event: Event): Promise<void> {
    event.preventDefault();
    if (!this.canEditSchema()) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      const items = Array.from(this.newSetAttrIds()).map((attribute_id, idx) => ({
        attribute_id,
        group_name: 'General',
        sort_order: idx * 10,
      }));
      await firstValueFrom(
        this.api.createAdminAttributeSet({
          code: this.newSetCode().trim(),
          name: this.newSetName().trim(),
          items,
        }),
      );
      this.statusMessage.set(`Jeu d'attributs « ${this.newSetName().trim()} » créé.`);
      this.newSetCode.set('');
      this.newSetName.set('');
      this.newSetAttrIds.set(new Set());
      this.setsResource.reload();
    } catch (err) {
      this.errorMessage.set(formatAdminApiError(err, "Impossible de créer le jeu d'attributs."));
    } finally {
      this.busy.set(false);
    }
  }

  protected async deleteSet(set: AdminAttributeSetDto): Promise<void> {
    if (!this.canEditSchema()) return;
    const confirmed = await this.confirmAction.confirm({
      title: `Supprimer le jeu « ${set.name} » ?`,
      message: "Le jeu d'attributs sera supprimé définitivement (refusé s'il est encore utilisé).",
      confirmLabel: 'Supprimer définitivement',
      destructive: true,
    });
    if (!confirmed) return;
    this.busy.set(true);
    this.errorMessage.set(null);
    try {
      await firstValueFrom(this.api.deleteAdminAttributeSet(set.id));
      this.statusMessage.set(`Jeu « ${set.name} » supprimé.`);
      this.setsResource.reload();
    } catch (err) {
      this.errorMessage.set(
        formatAdminApiError(err, "Impossible de supprimer un jeu d'attributs utilisé."),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
