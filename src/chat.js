const chat = document.querySelector('.chat');
chat.addEventListener('submit', event => {
  if (!event.target.classList.contains('ask')) return;
  if (chat.hasAttribute('aria-busy')) {
    event.preventDefault();
    return;
  }
  chat.setAttribute('aria-busy', 'true');
  event.submitter?.setAttribute('aria-disabled', 'true');
  chat.querySelector('[role=status]').textContent = 'Preparando respuesta…';
});
window.addEventListener('pageshow', event => {
  if (event.persisted) {
    chat.removeAttribute('aria-busy');
    chat.querySelectorAll('[aria-disabled]').forEach(b => b.removeAttribute('aria-disabled'));
    chat.querySelector('[role=status]').textContent = '';
  }
});
