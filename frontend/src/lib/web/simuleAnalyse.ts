// MODE SIMULÉ : analyse périodique des dossiers (docs/docker/API.md, section 13).
// `?analyse=1h|6h|12h|quotidienne` : réglage de départ (défaut : jamais) ; `&passage=partielle|echec|interrompue` : dernier
// passage ; `&attente` : le serveur attend ; `&utc` : serveur sans fuseau. `__comicrustWeb.passer()` : un passage de 4 s.
import type { EtatAnalyseAuto, EtatBibliotheque, Passage, Planification } from './analyseAuto.svelte';
import type { BaseCompte } from './cible';

const deux = (n: number) => String(n).padStart(2, '0');

export function creerAnalyseSimulee(ctx: { base: () => BaseCompte; admin: boolean; emettre: (nom: string, charge: unknown) => void; refuser: (statut: number, message: string) => never }) {
  const q = new URLSearchParams(location.search);
  const decalage = q.has('utc') ? 0 : -new Date().getTimezoneOffset();
  /** Date à l'heure du serveur, avec son décalage. */
  function iso(t: number): string {
    const d = new Date(t + decalage * 60_000).toISOString().slice(0, 19);
    const a = Math.abs(decalage);
    return `${d}${decalage < 0 ? '-' : '+'}${deux(Math.floor(a / 60))}:${deux(a % 60)}`;
  }
  const voulue = (q.get('analyse') ?? 'jamais') as Planification['frequence'];
  const plan: Record<'personnelle' | 'commune', Planification> = {
    personnelle: { frequence: voulue, heure: voulue === 'quotidienne' ? '03:00' : null },
    commune: { frequence: voulue, heure: voulue === 'quotidienne' ? '03:00' : null },
  };
  let enCours = false;

  const passage = (debut: number): Passage => {
    const resultat = (q.get('passage') ?? 'terminee') as Passage['resultat'];
    const rien = resultat === 'echec';
    return {
      debut: iso(debut), fin: iso(debut + 134_000), dureeSecondes: 134, resultat, message: rien ? 'La base de données ne répond pas.' : null,
      fichiers: rien ? 0 : 4990, ajoutes: rien ? 0 : 12, misAJour: rien ? 0 : 3, deplaces: 0, retrouves: 0, manquants: rien ? 0 : 1, erreurs: 0,
      dossiersSautes: resultat !== 'partielle' ? [] : [
        { dossier: '/bd/Comics', raison: 'vide', livres: 812, message: 'Dossier vide alors que 812 livres y sont connus : disque non monté ?' },
        { dossier: '/bd/Mangas/Thalor', raison: 'disparition', livres: 64, message: '64 livres ont disparu d\'un coup.' },
      ],
      autresSautes: 0, ignores: rien ? 0 : 2,
    };
  };
  let dernier: Passage | null = voulue === 'jamais' ? null : passage(Date.now() - 5 * 3_600_000);

  function prochain(p: Planification): string | null {
    if (p.frequence === 'jamais') return null;
    if (p.frequence !== 'quotidienne') return iso(Date.now() + parseInt(p.frequence, 10) * 3_600_000);
    const ici = iso(Date.now());
    const t = new Date(`${ici.slice(0, 11)}${p.heure}:00${ici.slice(19)}`).getTime();
    return iso(t > Date.now() ? t : t + 86_400_000);
  }
  function biblio(quoi: 'personnelle' | 'commune'): EtatBibliotheque {
    const b = ctx.base();
    const commune = quoi === 'commune';
    const motif = commune ? (b.cible === 'comicrack' ? 'Rien à régler : c\'est ComicRack qui ajoute les livres de cette bibliothèque.' : null)
      : b.source === 'commune' ? 'Suspendue : votre compte utilise la bibliothèque commune.' : null;
    const p = plan[quoi];
    const detaillee = !commune || ctx.admin;
    const actif = !motif && p.frequence !== 'jamais';
    return {
      disponible: !motif, motif, modifiable: detaillee, detaillee, planification: { ...p },
      etat: !actif ? 'inactive' : enCours ? 'enCours' : q.has('attente') ? 'attente' : 'planifiee', attente: actif && q.has('attente') ? 'un script est en cours' : null,
      prochain: !actif || enCours ? null : q.has('attente') ? iso(Date.now() + 600_000) : prochain(p),
      dernier: motif || !dernier ? null : detaillee ? dernier : { debut: dernier.debut, fin: dernier.fin, dureeSecondes: dernier.dureeSecondes },
    };
  }
  const lire = (): EtatAnalyseAuto => ({
    fuseau: { nom: q.has('utc') ? null : Intl.DateTimeFormat().resolvedOptions().timeZone, maintenant: iso(Date.now()) },
    personnelle: biblio('personnelle'), commune: ctx.base().source === 'commune' ? biblio('commune') : null,
  });

  return {
    lire,
    definir(a: { bibliotheque: 'personnelle' | 'commune'; planification: Planification }): EtatAnalyseAuto {
      const b = biblio(a.bibliotheque);
      if (!b.modifiable) ctx.refuser(403, 'Action réservée aux administrateurs.');
      if (!b.disponible) ctx.refuser(409, b.motif!);
      if (a.planification.frequence === 'quotidienne' && !/^([01]\d|2[0-3]):[0-5]\d$/.test(a.planification.heure ?? '')) ctx.refuser(400, 'Heure mal formée.');
      plan[a.bibliotheque] = { ...a.planification };
      return lire();
    },
    passer(): void {
      const quoi = ctx.base().source === 'commune' ? 'commune' : 'personnelle';
      const debut = Date.now();
      enCours = true;
      ctx.emettre('analyse-auto-etat', { bibliotheque: quoi });
      setTimeout(() => {
        enCours = false;
        dernier = passage(debut);
        ctx.emettre('bibliotheque-modifiee', { ids: [], origine: 'externe' });
        ctx.emettre('analyse-auto-etat', { bibliotheque: quoi });
      }, 4000);
    },
  };
}
