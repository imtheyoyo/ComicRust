//! Connexions entrantes : écriture bornée dans le temps et nombre de connexions par adresse.

use std::collections::HashMap;
use std::future::Future;
use std::hash::Hash;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Sleep;

/// Flux coupé quand l'envoi n'avance plus du tout pendant `delai` (client qui ne lit pas). Le moindre
/// progrès relance le délai : une grande image sur un réseau lent n'est pas coupée.
pub struct EcritureBornee<T> {
    flux: T,
    delai: Duration,
    attente: Option<Pin<Box<Sleep>>>,
}

impl<T> EcritureBornee<T> {
    pub fn nouvelle(flux: T, delai: Duration) -> Self {
        EcritureBornee { flux, delai, attente: None }
    }

    fn borner<R>(&mut self, cx: &mut Context<'_>, r: Poll<io::Result<R>>) -> Poll<io::Result<R>> {
        if r.is_ready() {
            self.attente = None;
            return r;
        }
        let delai = self.delai;
        let attente = self.attente.get_or_insert_with(|| Box::pin(tokio::time::sleep(delai)));
        match attente.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Err(io::ErrorKind::TimedOut.into())),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for EcritureBornee<T> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.flux).poll_read(cx, b)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for EcritureBornee<T> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.flux).poll_write(cx, b);
        self.borner(cx, r)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        b: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.flux).poll_write_vectored(cx, b);
        self.borner(cx, r)
    }

    fn is_write_vectored(&self) -> bool {
        self.flux.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let r = Pin::new(&mut self.flux).poll_flush(cx);
        self.borner(cx, r)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let r = Pin::new(&mut self.flux).poll_shutdown(cx);
        self.borner(cx, r)
    }
}

/// Nombre de places prises par clé (adresse, compte), avec un plafond.
pub struct Compteur<K> {
    max: usize,
    prises: Arc<Mutex<HashMap<K, usize>>>,
}

/// Place prise ; rendue à la destruction.
pub struct Place<K: Hash + Eq> {
    cle: K,
    prises: Arc<Mutex<HashMap<K, usize>>>,
}

impl<K: Hash + Eq + Clone> Compteur<K> {
    pub fn nouveau(max: usize) -> Self {
        Compteur { max, prises: Arc::default() }
    }

    /// `None` : plafond atteint pour cette clé.
    pub fn prendre(&self, cle: K) -> Option<Place<K>> {
        let mut g = self.prises.lock().unwrap_or_else(PoisonError::into_inner);
        let n = g.entry(cle.clone()).or_insert(0);
        if *n >= self.max {
            return None;
        }
        *n += 1;
        Some(Place { cle, prises: self.prises.clone() })
    }
}

impl<K: Hash + Eq> Drop for Place<K> {
    fn drop(&mut self) {
        let mut g = self.prises.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = g.get_mut(&self.cle) {
            *n -= 1;
            if *n == 0 {
                g.remove(&self.cle);
            }
        }
    }
}
