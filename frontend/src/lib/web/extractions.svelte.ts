// Extractions de pages lancées depuis cette page, pour l'encadré « Tâches du serveur ». Le serveur n'annonce
// pas leur progression : seuls le livre et le nombre de pages sont connus. Paquet web seulement.

export interface ExtractionEnCours {
  id: number;
  livre: string;
  pages: number;
}

class Extractions {
  enCours = $state.raw<ExtractionEnCours[]>([]);
  private numero = 0;

  suivre<T>(appel: Promise<T>, fichier: string, pages: number): Promise<T> {
    const id = ++this.numero;
    const nom = fichier.split(/[\\/]/).pop() ?? fichier;
    this.enCours = [...this.enCours, { id, livre: nom.replace(/\.[^.]+$/, ''), pages }];
    const fin = () => { this.enCours = this.enCours.filter((e) => e.id !== id); };
    appel.then(fin, fin);
    return appel;
  }
}

export const extractions = /* @__PURE__ */ new Extractions();

export const suivreExtraction = <T>(appel: Promise<T>, fichier: string, pages: number): Promise<T> => extractions.suivre(appel, fichier, pages);
