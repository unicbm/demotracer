/// <reference types="vite/client" />

declare module "virtual:demotracer-catalogs" {
  export const countryFlags: Readonly<Record<string, string>>;
  export const professionalsCatalogUrl: string;
  export const cosmeticsCatalogUrl: string;
}
