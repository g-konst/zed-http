; languages/http/runnables.scm

; Находим узел (request)
; @run указывает, где именно рисовать кнопку (на слове метода GET/POST)
; @url захватывает URL, чтобы мы могли использовать его в названии задачи
(request
  (method) @run
  (target_url) @url
  (#set! tag http-request))
