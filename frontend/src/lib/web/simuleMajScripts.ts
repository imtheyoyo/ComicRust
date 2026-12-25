// MODE SIMULÉ : mise à jour des scripts fournis (docs/docker/API.md, section 12.9).
// `?majScripts=ajour|ancien|echec|echecInstall` ; `installee` : lot de GitHub déjà en service ; `avis` : lot abandonné.
import type { EtatMajScripts, VerifLot } from './majScripts.svelte';

export function creerMajScriptsSimulee(ctx: { pause: (ms: number) => Promise<unknown>; etatScripts: () => Promise<unknown>; refuser: (statut: number, message: string) => never }) {
  const variante = new URLSearchParams(location.search).get('majScripts') ?? '';
  const IMAGE = '2026.12.25';
  const PUBLIEE = '2026.12.28.1';
  let source: EtatMajScripts['source'] = variante === 'installee' ? 'miseAJour' : 'image';
  const etat = (): EtatMajScripts => ({
    source, versionImage: IMAGE, versionInstallee: source === 'image' ? IMAGE : PUBLIEE,
    ...(variante === 'avis' && source === 'image' ? { avis: 'La mise à jour des scripts a été abandonnée : un de ses fichiers a changé sur le disque. Les scripts de l\'image sont en service.' } : {}),
  });
  function verif(): VerifLot {
    const ajour = variante === 'ajour' || source === 'miseAJour';
    const ancien = variante === 'ancien';
    return {
      versionLot: ancien ? '2026.12.20' : ajour && source === 'image' ? IMAGE : PUBLIEE, versionLotInstallee: etat().versionInstallee, versionImage: IMAGE, source,
      lotPlusAncien: ancien, scriptsAJour: ajour || ancien, aJour: 14, disponibles: ajour || ancien ? 0 : 4,
      changements: ajour || ancien ? [] : [
        { chemin: 'exemples/comic_vine.py', etat: 'miseAJour', taille: 48_200 }, { chemin: 'exemples/bedetheque/recherche.py', etat: 'miseAJour', taille: 31_000 },
        { chemin: 'exemples/nettoyage_titres.py', etat: 'nouveau', taille: 9_300 }, { chemin: 'exemples/ancien_export.py', etat: 'retire', taille: 0 },
      ],
    };
  }
  return async (nom: string, a: Record<string, unknown>): Promise<unknown> => {
    switch (nom) {
      case 'scripts_maj_etat': return etat();
      case 'scripts_maj_verifier':
        await ctx.pause(900);
        if (variante === 'echec') ctx.refuser(502, 'GitHub injoignable : vérifiez la connexion du serveur à Internet.');
        return verif();
      case 'scripts_maj_installer':
        await ctx.pause(2500);
        if (variante === 'echecInstall') ctx.refuser(409, 'La version publiée a changé depuis la recherche : recherchez de nouveau. Rien n\'a été modifié.');
        if (a.versionLot !== PUBLIEE) ctx.refuser(409, 'Version inattendue.');
        source = 'miseAJour';
        return { bilan: { versionLot: PUBLIEE, installes: verif().changements.map((c) => c.chemin), sauvegardes: [] }, etat: await ctx.etatScripts(), maj: etat() };
      case 'scripts_maj_image':
        await ctx.pause(600);
        source = 'image';
        return { etat: await ctx.etatScripts(), maj: etat() };
    }
  };
}
