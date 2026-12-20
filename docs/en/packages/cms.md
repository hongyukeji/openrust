# CMS models and sections

Enable `cms` to define content models and organize site sections. The module provides management resources and migrations. Provide visitor pages and public content endpoints separately in the application.

## Installation {#installation}

Follow [module installation](modules.md#installation) with `./artisan install:cms`, rebuild and migrate. Install Admin for the built-in UI at `/admin/cms-sections`. On an existing application, use `./artisan module:migrate Cms --force` to run the module migrations. The paths below are relative to `/api/admin/v1` in the [session API](admin.md#api).

## Define a content model {#models}

Open `/admin/cms-models` or send the following to `POST /cms-models`. Grant `cms.model.view_any`, `cms.model.view`, `cms.model.create` and `cms.model.update` as needed. Each account manages its own models. A model defines fields without creating a table for each type.

```json
{
  "handle": "news",
  "title": "News",
  "attributes": [
    {"handle": "title", "label": "Title", "kind": "text"},
    {"handle": "weight", "label": "Weight", "kind": "integer"},
    {"handle": "starts", "label": "Starts", "kind": "datetime"}
  ]
}
```

Use a unique handle per account for models and per model for fields. Start with a lowercase ASCII letter and use only lowercase ASCII letters, digits and underscores, up to 48 characters. System keys such as `id`, `owner_id` and `revision` are reserved. Add up to 100 fields of type `text`, `integer` or `datetime`.

Read the ordered fields with `GET /cms-models/7`. To rename the model, send `{"title":"Updates","versions":{"7":1}}` to `PATCH /cms-models/7`, substituting the current ID and revision. Omit `attributes` to leave fields intact. To reorder, relabel or append fields, send the full array with the existing field IDs. Saved handles and field types are fixed. Deleting saved fields or the model is unavailable. A 422 identifies invalid input. After a 409, reload before editing.

## Create and move sections {#sections}

Grant `cms.section.view_any`, `view`, `create`, `update` and `delete` as needed, prefixing each with `cms.section.`. Accounts manage only their own sections. Send the following to `POST /cms-sections`. A title is required and may contain up to 100 characters. The optional description accepts up to 500 characters.

```json
{"title":"News","parent_id":0,"description":"Press releases"}
```

Use `parent_id: 0` for a root section. Use the returned ID as the parent of a child. Read the tree with `GET /cms-sections?tree=1`. Move a branch with `PATCH /cms-sections/7` and `{"parent_id":2,"versions":{"7":1}}`, substituting actual IDs and the current revision. A parent cannot be the section itself, a descendant, or another account’s section. Move or delete children before deleting their parent.

## Order siblings {#ordering}

Use the [tree controls](admin.md#category-tree) to reorder sections under one parent. Send `parent`, all sibling `ids` in the desired order and their `versions` to `POST /cms-sections/reorder`. On a 409 response, reload and review the changes before trying again.
