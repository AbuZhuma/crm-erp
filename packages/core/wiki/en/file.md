# File

Field type: files attached to a record. PDF, PNG, JPEG and WebP are taken; the kind is told by the file's contents. One file by default, up to ten with `multiple = true`. `accept` narrows the kinds: `["pdf"]`, `["image"]`.

A file is uploaded first (`POST /workspaces/{ws}/files`, the multipart part `file`), then its ID goes into the field when the record is created or changed. Whoever reads the record and the field may download it: `GET /workspaces/{ws}/files/{id}`, with `?inline=1` to view. A file removed from the field is not erased: the record's history may bring it back. An upload never attached is removed after a day.

The server sets the limits: 25 MB a file and 5 GB a workspace by default. Filters: empty and not empty only.
