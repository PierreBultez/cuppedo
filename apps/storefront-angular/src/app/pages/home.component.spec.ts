import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { HomeComponent } from './home.component';

describe('HomeComponent', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [HomeComponent],
      providers: [provideRouter([]), provideHttpClient(), provideHttpClientTesting()],
    }).compileComponents();
  });

  it('renders fallbacks instead of throwing when the bootstrap API is unavailable', async () => {
    const fixture = TestBed.createComponent(HomeComponent);
    fixture.detectChanges();
    TestBed.inject(HttpTestingController)
      .expectOne('/api/store/v1/bootstrap')
      .flush(
        { type: 'urn:cuppedo:error:service_unavailable', title: 'Unavailable', status: 503 },
        { status: 503, statusText: 'Service Unavailable' },
      );
    await fixture.whenStable();
    // Reading `resource.value()` in an error state throws: the template must guard it.
    expect(() => fixture.detectChanges()).not.toThrow();
    expect(fixture.nativeElement.textContent).toContain('Boutique Cuppedo');
  });
});
